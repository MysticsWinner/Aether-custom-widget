// Copyright (c) Aether Platform. Licensed under the MIT License.

using CustomWidget.Dashboard.Services;
using CustomWidget.Dashboard.ViewModels;
using Microsoft.Extensions.DependencyInjection;
using Microsoft.UI.Xaml.Controls;

namespace CustomWidget.Dashboard.Pages;

/// <summary>
/// Marketplace preview page — displays an explicit Under Development notice and upcoming
/// capability roadmap while remote registry distribution is being built (FR-056).
/// </summary>
public sealed partial class MarketplacePage : Page
{
    private const string LogSource = "MarketplacePage";
    private readonly MarketplaceViewModel _vm;

    public MarketplacePage()
    {
        this.InitializeComponent();
        _vm = App.Services.GetRequiredService<MarketplaceViewModel>();
        DevNoticeBar.Message = _vm.DevelopmentNotice;

        this.Loaded += (_, _) => DashboardLogger.Debug(LogSource, "MarketplacePage (Under Development preview) loaded");
        this.Unloaded += (_, _) => DashboardLogger.Debug(LogSource, "MarketplacePage unloaded");
        DashboardLogger.Debug(LogSource, "MarketplacePage constructed");
    }
}
