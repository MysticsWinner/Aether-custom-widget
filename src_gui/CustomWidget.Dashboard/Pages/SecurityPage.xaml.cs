// Copyright (c) Aether Platform. Licensed under the MIT License.

using CustomWidget.Dashboard.Services;
using CustomWidget.Dashboard.ViewModels;
using Microsoft.Extensions.DependencyInjection;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace CustomWidget.Dashboard.Pages;

public sealed partial class SecurityPage : Page
{
    private const string LogSource = "SecurityPage";
    private readonly SecurityViewModel _vm;

    public SecurityPage()
    {
        this.InitializeComponent();
        _vm = App.Services.GetRequiredService<SecurityViewModel>();
        CapabilityList.ItemsSource = _vm.Capabilities;
        AuditList.ItemsSource = _vm.AuditLogs;

        _vm.PropertyChanged += (s, e) =>
        {
            if (e.PropertyName == nameof(_vm.StatusMessage))
            {
                StatusText.Text = _vm.StatusMessage;
            }
        };

        this.Loaded += (_, _) =>
        {
            _ = _vm.LoadSecurityStatusCommand.ExecuteAsync(null);
            DashboardLogger.Debug(LogSource, "SecurityPage loaded & refreshing security audit");
        };

        this.Unloaded += (_, _) => DashboardLogger.Debug(LogSource, "SecurityPage unloaded");
        DashboardLogger.Debug(LogSource, "SecurityPage constructed");
    }

    private void RefreshBtn_Click(object sender, RoutedEventArgs e)
    {
        DashboardLogger.Info(LogSource, "Refresh Security Audit clicked");
        _ = _vm.LoadSecurityStatusCommand.ExecuteAsync(null);
    }

    private void VerifyChainBtn_Click(object sender, RoutedEventArgs e)
    {
        DashboardLogger.Info(LogSource, "Verify Audit Chain clicked");
        _ = _vm.VerifyAuditChainAsync();
    }

    private async void TestFirewallBtn_Click(object sender, RoutedEventArgs e)
    {
        string widgetId = FirewallWidgetInput.Text.Trim();
        string domain = FirewallDomainInput.Text.Trim();
        if (string.IsNullOrWhiteSpace(widgetId) || string.IsNullOrWhiteSpace(domain))
        {
            FirewallResultText.Text = "✗ Widget ID and domain are required.";
            return;
        }
        var (allowed, reason) = await _vm.CheckFirewallAsync(widgetId, domain);
        FirewallResultText.Text = allowed
            ? $"✓ ALLOWED: '{widgetId}' → '{domain}' ({reason})"
            : $"✗ BLOCKED: '{widgetId}' → '{domain}' ({reason})";
    }
}
