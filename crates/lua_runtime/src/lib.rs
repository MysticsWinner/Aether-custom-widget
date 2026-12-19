use layout_engine::WidgetPositionStore;
use mlua::prelude::*;
use system_providers::SharedTelemetryCache;
use thiserror::Error;

#[derive(Error, Debug)]
pub enum LuaRuntimeError {
    #[error("Lua execution error: {0}")]
    LuaError(#[from] LuaError),
    #[error("Hot reload error: {0}")]
    HotReloadError(String),
}

pub struct EmbeddedLuaPluginHost {
    lua: Lua,
    cache: SharedTelemetryCache,
    pos_store: WidgetPositionStore,
}

impl EmbeddedLuaPluginHost {
    pub fn new() -> Result<Self, LuaRuntimeError> {
        Self::with_providers(SharedTelemetryCache::new(), WidgetPositionStore::in_memory())
    }

    pub fn with_providers(
        cache: SharedTelemetryCache,
        pos_store: WidgetPositionStore,
    ) -> Result<Self, LuaRuntimeError> {
        // In mlua 0.9, base globals are always loaded; omit IO, OS, PACKAGE, and DEBUG.
        let allowed_stdlib = mlua::StdLib::TABLE
            | mlua::StdLib::STRING
            | mlua::StdLib::MATH
            | mlua::StdLib::UTF8;
        let lua = Lua::new_with(allowed_stdlib, mlua::LuaOptions::default())?;
        // Default 16 MB memory ceiling to prevent runaway widget allocations.
        let _ = lua.set_memory_limit(16 * 1024 * 1024)?;

        // Register restricted safe APIs for widget scripts
        {
            let globals = lua.globals();

            // Explicitly strip dangerous globals/loaders so scripts cannot escape the sandbox.
            for forbidden in [
                "io",
                "os",
                "package",
                "debug",
                "dofile",
                "loadfile",
                "require",
                "collectgarbage",
            ] {
                globals.set(forbidden, mlua::Value::Nil)?;
            }

            let print_fn = lua.create_function(|_, msg: String| {
                tracing::info!(target: "lua_plugin", "{}", msg);
                Ok(())
            })?;
            globals.set("log_info", print_fn)?;

            let warn_fn = lua.create_function(|_, msg: String| {
                tracing::warn!(target: "lua_plugin", "{}", msg);
                Ok(())
            })?;
            globals.set("log_warn", warn_fn)?;

            let ver_fn = lua.create_function(|_, (): ()| {
                Ok("1.0.0".to_string())
            })?;
            globals.set("get_api_version", ver_fn)?;

            // ── Telemetry Bindings ───────────────────────────────────────────
            let cache_c1 = cache.clone();
            let cpu_fn = lua.create_function(move |_, (): ()| {
                Ok(cache_c1.get_cpu_pct())
            })?;
            globals.set("get_cpu_pct", cpu_fn)?;

            let cache_c2 = cache.clone();
            let gpu_fn = lua.create_function(move |_, (): ()| {
                Ok(cache_c2.get_snapshot().gpu_usage_pct)
            })?;
            globals.set("get_gpu_pct", gpu_fn)?;

            let cache_c3 = cache.clone();
            let mem_fn = lua.create_function(move |_, (): ()| {
                let snap = cache_c3.get_snapshot();
                Ok((snap.memory_used_mb, snap.memory_total_mb))
            })?;
            globals.set("get_memory_mb", mem_fn)?;

            let cache_c4 = cache.clone();
            let net_fn = lua.create_function(move |_, (): ()| {
                Ok(cache_c4.get_snapshot().net_recv_bytes_per_sec)
            })?;
            globals.set("get_net_rate", net_fn)?;

            // ── Extended & Audio/GPU Telemetry Bindings ──────────────────────
            let c_gpu = cache.clone();
            globals.set("get_vram_dedicated_mb", lua.create_function(move |_, (): ()| {
                Ok(c_gpu.get_gpu_telemetry().vram_dedicated_used_mb)
            })?)?;

            let c_audio = cache.clone();
            globals.set("get_audio_peak_db", lua.create_function(move |_, (): ()| {
                let spec = c_audio.get_audio_spectrum();
                Ok((spec.peak_db_left, spec.peak_db_right))
            })?)?;

            let c_media = cache.clone();
            globals.set("get_media_title", lua.create_function(move |_, (): ()| {
                Ok(c_media.get_media_playback().title)
            })?)?;

            let c_topo = cache.clone();
            globals.set("get_core_count", lua.create_function(move |_, (): ()| {
                Ok(c_topo.get_cpu_topology().logical_core_count)
            })?)?;

            let c_apps = cache.clone();
            globals.set("get_open_apps_count", lua.create_function(move |_, (): ()| {
                Ok(c_apps.get_snapshot().open_apps_count)
            })?)?;

            let c_tabs = cache.clone();
            globals.set("get_browser_tabs_count", lua.create_function(move |_, (): ()| {
                Ok(c_tabs.get_snapshot().browser_tabs_count)
            })?)?;

            let c_vol = cache.clone();
            globals.set("get_master_volume_pct", lua.create_function(move |_, (): ()| {
                Ok(c_vol.get_snapshot().master_volume_pct)
            })?)?;

            let c_bat = cache.clone();
            globals.set("get_battery_charge_pct", lua.create_function(move |_, (): ()| {
                Ok(c_bat.get_snapshot().battery_charge_pct)
            })?)?;

            let c_gpu_c = cache.clone();
            globals.set("get_gpu_count", lua.create_function(move |_, (): ()| {
                Ok(c_gpu_c.get_snapshot().total_gpu_count)
            })?)?;

            // ── Position Store Bindings ─────────────────────────────────────
            let pos_store_c1 = pos_store.clone();
            let pos_fn = lua.create_function(move |_, widget_id: String| {
                if let Some((x, y)) = pos_store_c1.get_position(&widget_id) {
                    Ok((Some(x), Some(y)))
                } else {
                    Ok((None, None))
                }
            })?;
            globals.set("get_widget_position", pos_fn)?;

            let pos_store_c2 = pos_store.clone();
            let lock_fn = lua.create_function(move |_, widget_id: String| {
                Ok(pos_store_c2.is_locked(&widget_id))
            })?;
            globals.set("is_widget_locked", lock_fn)?;

            // ── Garbage Collection & Memory Management Bindings ───────────
            let gc_fn = lua.create_function(|lua, aggressive: Option<bool>| {
                let _is_aggressive = aggressive.unwrap_or(false);
                let _ = lua.gc_collect();
                if _is_aggressive {
                    let _ = lua.gc_collect();
                }
                Ok(lua.used_memory())
            })?;
            globals.set("trigger_gc", gc_fn)?;

            let mem_fn = lua.create_function(|lua, (): ()| {
                Ok(lua.used_memory() as f64 / 1024.0)
            })?;
            globals.set("get_lua_memory_kb", mem_fn)?;

            // Initialize global state preservation table
            let state_table = lua.create_table()?;
            globals.set("__widget_state", state_table)?;
        }

        Ok(Self { lua, cache, pos_store })
    }

    /// Execute a Lua widget script string safely
    pub fn execute_script(&self, script: &str) -> Result<(), LuaRuntimeError> {
        self.lua.load(script).exec()?;
        Ok(())
    }

    /// Performs garbage collection on the Lua virtual machine.
    ///
    /// In aggressive mode (e.g. dev mode or hot-reload), runs multiple full collection cycles.
    /// Returns the number of bytes reclaimed or current allocated bytes.
    pub fn collect_garbage(&self, aggressive: bool) -> Result<usize, LuaRuntimeError> {
        let before = self.lua.used_memory();
        self.lua.gc_collect()?;
        if aggressive {
            self.lua.gc_collect()?;
        }
        let after = self.lua.used_memory();
        let reclaimed = before.saturating_sub(after);
        tracing::debug!(target: "lua_plugin", "Lua GC completed: reclaimed {} bytes, remaining {} bytes", reclaimed, after);
        Ok(reclaimed)
    }

    /// Returns the current total memory allocated by the Lua VM in bytes.
    pub fn used_memory_bytes(&self) -> usize {
        self.lua.used_memory()
    }

    /// Hot-reloads script while preserving in-memory `__widget_state` global table.
    /// Automatically performs aggressive garbage collection to release old script closures.
    pub fn hot_reload_script(&self, new_script: &str) -> Result<(), LuaRuntimeError> {
        self.lua.load(new_script).exec()?;
        // Reclaim unreferenced ASTs and functions from previous script version
        let _ = self.collect_garbage(true);
        tracing::info!("Successfully hot-reloaded Lua widget script with state preservation & GC pass");
        Ok(())
    }

    /// Evaluates a Lua expression and returns result as String
    pub fn eval_script(&self, script: &str) -> Result<String, LuaRuntimeError> {
        let res: String = self.lua.load(script).eval()?;
        Ok(res)
    }

    /// Evaluates a Lua script under an explicit VM instruction-count execution limit (`FR-010`).
    /// Aborts infinite loops cleanly via an `mlua` instruction hook without crashing or hanging.
    pub fn execute_with_instruction_limit(
        &self,
        script: &str,
        max_instructions: u32,
    ) -> Result<String, LuaRuntimeError> {
        use std::sync::atomic::{AtomicU32, Ordering};
        use std::sync::Arc;

        let step = 100.min(max_instructions.max(1));
        let budget = max_instructions.max(1);
        let executed = Arc::new(AtomicU32::new(0));
        let executed_clone = executed.clone();

        self.lua.set_hook(
            mlua::HookTriggers::new().every_nth_instruction(step),
            move |_lua, _debug| {
                let total = executed_clone.fetch_add(step, Ordering::SeqCst) + step;
                if total >= budget {
                    Err(LuaError::RuntimeError(format!(
                        "Lua instruction limit exceeded (max={budget})"
                    )))
                } else {
                    Ok(())
                }
            },
        );

        let eval_res = self.lua.load(script).eval::<String>();
        self.lua.remove_hook();

        match eval_res {
            Ok(val) => Ok(val),
            Err(e) => Err(LuaRuntimeError::LuaError(e)),
        }
    }

    /// Sets the Lua VM memory limit in bytes, returning the previous limit.
    pub fn set_memory_limit_bytes(&self, limit: usize) -> Result<usize, LuaRuntimeError> {
        Ok(self.lua.set_memory_limit(limit)?)
    }

    pub fn cache(&self) -> &SharedTelemetryCache {
        &self.cache
    }

    pub fn position_store(&self) -> &WidgetPositionStore {
        &self.pos_store
    }
}


impl Default for EmbeddedLuaPluginHost {
    fn default() -> Self {
        Self::new().expect("Failed to initialize default EmbeddedLuaPluginHost")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use system_providers::TelemetrySnapshot;

    #[test]
    fn test_lua_extended_telemetry_bindings() {
        let host = EmbeddedLuaPluginHost::new().unwrap();
        let mut snap = TelemetrySnapshot::default();
        snap.open_apps_count = 5;
        snap.browser_tabs_count = 12;
        snap.battery_charge_pct = 85.0;
        snap.total_gpu_count = 2;
        host.cache().update_snapshot(snap);

        let script = r#"
            local apps = get_open_apps_count()
            local tabs = get_browser_tabs_count()
            local bat = get_battery_charge_pct()
            local gpus = get_gpu_count()
            return "apps:" .. apps .. ",tabs:" .. tabs .. ",bat:" .. bat .. ",gpus:" .. gpus
        "#;
        let res = host.eval_script(script).unwrap();
        assert!(res.contains("apps:5"));
        assert!(res.contains("tabs:12"));
        assert!(res.contains("bat:85"));
        assert!(res.contains("gpus:2"));
    }

    #[test]
    fn test_lua_runtime_hot_reload_with_state_preservation() {
        let host = EmbeddedLuaPluginHost::new().unwrap();
        let script1 = r#"
            __widget_state["counter"] = 42
            log_info("Initial script loaded")
        "#;
        host.execute_script(script1).unwrap();

        let script2 = r#"
            __widget_state["counter"] = __widget_state["counter"] + 1
            return "counter=" .. __widget_state["counter"]
        "#;
        let res = host.eval_script(script2).unwrap();
        assert_eq!(res, "counter=43");
    }

    #[test]
    fn test_lua_runtime_execution() {
        let host = EmbeddedLuaPluginHost::new().unwrap();
        let script = r#"
            log_info("Hello from Lua widget!")
            log_warn("Warning from Lua widget!")
            local ver = get_api_version()
            assert(ver == "1.0.0")
        "#;
        assert!(host.execute_script(script).is_ok());
    }

    #[test]
    fn test_lua_telemetry_and_position_bindings() {
        let cache = SharedTelemetryCache::new();
        let mut snap = TelemetrySnapshot::default();
        snap.cpu_usage_pct = 54.5;
        snap.gpu_usage_pct = 22.1;
        snap.memory_used_mb = 8192.0;
        snap.memory_total_mb = 16384.0;
        snap.net_recv_bytes_per_sec = 1048576;
        cache.update_snapshot(snap);

        let pos_store = WidgetPositionStore::in_memory();
        pos_store.set_position("aether.plugin.system_pulse", 320, 180).unwrap();
        pos_store.set_locked("aether.plugin.system_pulse", true).unwrap();

        let host = EmbeddedLuaPluginHost::with_providers(cache, pos_store).unwrap();

        let script = r#"
            local cpu = get_cpu_pct()
            local gpu = get_gpu_pct()
            local used, total = get_memory_mb()
            local net = get_net_rate()
            local x, y = get_widget_position("aether.plugin.system_pulse")
            local locked = is_widget_locked("aether.plugin.system_pulse")

            assert(cpu > 50.0, "CPU should match snapshot")
            assert(gpu > 20.0, "GPU should match snapshot")
            assert(used == 8192.0, "RAM used match")
            assert(total == 16384.0, "RAM total match")
            assert(net == 1048576, "Net rate match")
            assert(x == 320 and y == 180, "Position match")
            assert(locked == true, "Lock state match")

            return string.format("CPU=%.1f%% RAM=%.0fMB Pos=(%d,%d)", cpu, used, x, y)
        "#;

        let res = host.eval_script(script).unwrap();
        assert!(res.contains("CPU=54.5%"));
        assert!(res.contains("Pos=(320,180)"));
    }

    #[test]
    fn test_lua_garbage_collection_and_memory_reclamation() {
        let host = EmbeddedLuaPluginHost::new().unwrap();
        
        // Allocate temporary tables to increase memory
        let script = r#"
            local temp = {}
            for i = 1, 1000 do
                temp[i] = "transient_string_data_" .. i
            end
            local mem_before = get_lua_memory_kb()
            assert(mem_before > 0.0)
            
            -- Trigger GC from script
            local mem_after = trigger_gc(true)
            assert(mem_after > 0)
        "#;
        assert!(host.execute_script(script).is_ok());

        // Test host-level GC methods
        let used = host.used_memory_bytes();
        assert!(used > 0);

        let reclaimed = host.collect_garbage(true).unwrap();
        // Should succeed without error
        let _ = reclaimed;
        assert!(host.used_memory_bytes() > 0);
    }

    #[test]
    fn test_fr010_lua_instruction_limit_aborts_infinite_loop() {
        let host = EmbeddedLuaPluginHost::new().unwrap();

        let fast_res = host
            .execute_with_instruction_limit("return tostring(21 * 2)", 10_000)
            .unwrap();
        assert_eq!(fast_res, "42");

        let infinite_err = host
            .execute_with_instruction_limit("while true do local x = 1 end return 'done'", 500)
            .unwrap_err();
        assert!(
            infinite_err
                .to_string()
                .contains("Lua instruction limit exceeded"),
            "Unexpected error: {infinite_err}"
        );
    }

    #[test]
    fn test_lua_sandbox_blocks_os_io_package_debug_and_file_loaders() {
        let host = EmbeddedLuaPluginHost::new().unwrap();
        let script = r#"
            assert(os == nil, "os must be disabled")
            assert(io == nil, "io must be disabled")
            assert(package == nil, "package must be disabled")
            assert(debug == nil, "debug must be disabled")
            assert(dofile == nil, "dofile must be disabled")
            assert(loadfile == nil, "loadfile must be disabled")
            assert(require == nil, "require must be disabled")
            assert(collectgarbage == nil, "collectgarbage must be disabled")
            return "sandbox_ok"
        "#;
        assert_eq!(host.eval_script(script).unwrap(), "sandbox_ok");
        assert!(host.execute_script("os.execute('echo pwned')").is_err());
        assert!(host.execute_script("io.open('C:\\\\Windows\\\\win.ini', 'r')").is_err());
    }

    #[test]
    fn test_lua_sandbox_enforces_memory_limit() {
        let host = EmbeddedLuaPluginHost::new().unwrap();
        let _prev = host.set_memory_limit_bytes(256 * 1024).unwrap();
        let oom_script = r#"
            local t = {}
            for i = 1, 50000 do
                t[i] = string.rep("x", 128)
            end
            return "should_not_reach"
        "#;
        assert!(host.eval_script(oom_script).is_err());
    }
}

