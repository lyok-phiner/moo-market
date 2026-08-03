//! RS1m Phase 7.B — Automated dependency audit checks.
//!
//! Compile-time and source-scanning assertions enforcing dependency rules.
//! No production behavior is affected.

/// Check that renderer has no forbidden dependencies in production code.
#[cfg(test)]
mod renderer_dependency_boundary {
    #[test]
    fn renderer_does_not_import_forbidden() {
        let source = include_str!("../../crates/moo-tui-core/src/tui_renderer/renderer.rs");
        let prod = source.split("#[cfg(test)]").next().unwrap_or(source);
        assert!(
            !prod.contains("rs_store"),
            "Renderer must not import rs_store"
        );
        assert!(
            !prod.contains("SessionCache"),
            "Renderer must not import SessionCache"
        );
        assert!(
            !prod.contains("rs_pipeline"),
            "Renderer must not import rs_pipeline"
        );
        assert!(
            !prod.contains("app::runtime"),
            "Renderer must not import app::runtime"
        );
    }
}

/// Check that widget has no forbidden dependencies.
#[cfg(test)]
mod widget_dependency_boundary {
    #[test]
    fn widget_does_not_import_forbidden() {
        let source = include_str!("../../crates/moo-tui-core/src/tui/rs_widget/widget.rs");
        let prod = source.split("#[cfg(test)]").next().unwrap_or(source);
        assert!(
            !prod.contains("rs_store"),
            "Widget must not import rs_store"
        );
        assert!(
            !prod.contains("SessionCache"),
            "Widget must not import SessionCache"
        );
        assert!(
            !prod.contains("rs_pipeline"),
            "Widget must not import rs_pipeline"
        );
    }
}

/// Check that screen has no forbidden dependencies.
#[cfg(test)]
mod screen_dependency_boundary {
    #[test]
    fn screen_does_not_import_forbidden() {
        let source = include_str!("../../crates/moo-tui-core/src/tui/screen/rs_curve_panel.rs");
        let prod = source.split("#[cfg(test)]").next().unwrap_or(source);
        assert!(
            !prod.contains("rs_pipeline"),
            "Screen must not import rs_pipeline"
        );
        assert!(!prod.contains("RSStore"), "Screen must not import RSStore");
        assert!(
            !prod.contains("SessionCache"),
            "Screen must not import SessionCache"
        );
    }
}

/// Check that lower-level modules do not import application runtime.
#[cfg(test)]
mod no_reverse_dependencies {
    fn check_no_app(source: &str, label: &str) {
        let prod = source.split("#[cfg(test)]").next().unwrap_or(source);
        assert!(
            !prod.contains("crate::app"),
            "{label}: must not import crate::app"
        );
    }

    #[test]
    fn opend_connection() {
        check_no_app(
            include_str!("../opend_connection/manager.rs"),
            "opend_connection",
        );
    }
    #[test]
    fn subscription() {
        check_no_app(
            include_str!("../../crates/moo-daemon-core/src/subscription/subscription_registry.rs"),
            "subscription",
        );
    }
    #[test]
    fn normalizer() {
        check_no_app(
            include_str!("../normalizer/event_normalizer.rs"),
            "normalizer",
        );
    }
    #[test]
    fn bar_aggregator() {
        check_no_app(include_str!("../bar_aggregator/core.rs"), "bar_aggregator");
    }
    #[test]
    fn session_cache_ingestion() {
        check_no_app(
            include_str!("../session_cache_ingestion/session_ingestion.rs"),
            "session_cache_ingestion",
        );
    }
    #[test]
    fn session_cache_query() {
        check_no_app(
            include_str!("../session_cache_query/query.rs"),
            "session_cache_query",
        );
    }
    #[test]
    fn rs_pipeline() {
        check_no_app(include_str!("../rs_pipeline/incremental.rs"), "rs_pipeline");
    }
    #[test]
    fn rs_store() {
        check_no_app(include_str!("../rs_store/core.rs"), "rs_store");
    }
    #[test]
    fn tui_rs_data() {
        check_no_app(
            include_str!("../../crates/moo-tui-core/src/tui_rs_data/provider.rs"),
            "tui_rs_data",
        );
    }
    #[test]
    fn tui_curve() {
        check_no_app(
            include_str!("../../crates/moo-tui-core/src/tui_curve/curve_layout.rs"),
            "tui_curve",
        );
    }
    #[test]
    fn tui_renderer() {
        check_no_app(
            include_str!("../../crates/moo-tui-core/src/tui_renderer/renderer.rs"),
            "tui_renderer",
        );
    }
    #[test]
    fn tui_rs_widget() {
        check_no_app(
            include_str!("../../crates/moo-tui-core/src/tui/rs_widget/widget.rs"),
            "tui::rs_widget",
        );
    }
    #[test]
    fn tui_screen() {
        check_no_app(
            include_str!("../../crates/moo-tui-core/src/tui/screen/rs_curve_panel.rs"),
            "tui::screen",
        );
    }
}

/// Check that production modules form a DAG with expected imports.
#[cfg(test)]
mod dag_check {
    #[test]
    fn opend_connection_imports_transport() {
        let prod = include_str!("../opend_connection/manager.rs")
            .split("#[cfg(test)]")
            .next()
            .unwrap_or("");
        assert!(prod.contains("crate::transport") || prod.contains("crate::opend"));
    }

    #[test]
    fn bar_aggregator_imports_normalizer() {
        let prod = include_str!("../bar_aggregator/core.rs")
            .split("#[cfg(test)]")
            .next()
            .unwrap_or("");
        assert!(prod.contains("crate::normalizer"));
    }

    #[test]
    fn rs_pipeline_imports_session_cache_query() {
        let prod = include_str!("../rs_pipeline/incremental.rs")
            .split("#[cfg(test)]")
            .next()
            .unwrap_or("");
        assert!(prod.contains("crate::session_cache_query"));
    }

    #[test]
    fn tui_rs_data_imports_rs_store() {
        let prod = include_str!("../../crates/moo-tui-core/src/tui_rs_data/provider.rs")
            .split("#[cfg(test)]")
            .next()
            .unwrap_or("");
        // 000S.13: the TUI crate imports the root store via the `moo` crate.
        assert!(prod.contains("moo::rs_store"));
    }

    #[test]
    fn tui_curve_imports_rs_data() {
        let prod = include_str!("../../crates/moo-tui-core/src/tui_curve/curve_layout.rs")
            .split("#[cfg(test)]")
            .next()
            .unwrap_or("");
        assert!(prod.contains("crate::tui_rs_data"));
    }

    #[test]
    fn tui_renderer_imports_curve() {
        let prod = include_str!("../../crates/moo-tui-core/src/tui_renderer/renderer.rs")
            .split("#[cfg(test)]")
            .next()
            .unwrap_or("");
        assert!(prod.contains("crate::tui_curve"));
    }
}
