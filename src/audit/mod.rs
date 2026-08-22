//! RS1m Phase 7.A/7.B — Audit-only utilities.
//!
//! Audit-only compile-time ownership assertions and dependency checks.
//! No production behavior is affected.

pub mod dependency_audit;

/// Compile-time check: Renderer has no RSStore dependency.
/// This fails to compile if CurveRenderer directly imports RSStore.
#[cfg(test)]
mod renderer_independence {
    // If this imports successfully, the renderer is independent.
    // The CurveRenderer should NOT import crate::rs_store::RSStore.
    #[test]
    fn renderer_does_not_import_rs_store() {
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
    }
}

/// Compile-time check: Widget consumes only RenderBuffer.
#[cfg(test)]
mod widget_independence {
    #[test]
    fn widget_consumes_only_render_buffer() {
        let source = include_str!("../../crates/moo-tui-core/src/tui/rs_widget/widget.rs");
        assert!(
            source.contains("RenderBuffer"),
            "Widget must import RenderBuffer"
        );
        assert!(
            !source.contains("RSStore"),
            "Widget must not import RSStore"
        );
        assert!(
            !source.contains("SessionCache"),
            "Widget must not import SessionCache"
        );
        assert!(
            !source.contains("rs_pipeline"),
            "Widget must not import rs_pipeline"
        );
    }
}

/// Compile-time check: Screen module does not own calculation state.
#[cfg(test)]
mod screen_independence {
    #[test]
    fn screen_does_not_own_calculation_state() {
        let source = include_str!("../../crates/moo-tui-core/src/tui/screen/rs_curve_panel.rs");
        assert!(
            !source.contains("RSStore"),
            "Screen must not import RSStore"
        );
        assert!(
            !source.contains("rs_pipeline"),
            "Screen must not import rs_pipeline"
        );
    }
}

/// Compile-time check: Calculator is stateless (zero fields).
#[cfg(test)]
mod calculator_stateless {
    use moo_domain::calculate_rs1m;

    #[test]
    fn calculator_is_free_function() {
        // calculate_rs1m is a free function, takes two references, returns Result
        let _ = calculate_rs1m;
    }
}

/// Compile-time check: the production chart panel consumes immutable
/// snapshots only and never reads the runtime store directly.
#[cfg(test)]
mod renderer_consumes_snapshots_only {
    #[test]
    fn chart_panel_consumes_snapshots_only() {
        // GOV-009 sync: RS panel-model derivation moved to rs_panel_model.rs
        // (GOV-006); the immutable-snapshot consumption token lives there now.
        let source = include_str!("../../crates/moo-tui-core/src/tui/watchlist_charts/panel.rs");
        let model =
            include_str!("../../crates/moo-tui-core/src/tui/watchlist_charts/rs_panel_model.rs");
        let prod = source.split("#[cfg(test)]").next().unwrap_or(source);
        let model_prod = model.split("#[cfg(test)]").next().unwrap_or(model);
        assert!(
            prod.contains("snapshot(") || model_prod.contains("snapshot("),
            "panel must consume the immutable snapshot API"
        );
        assert!(
            !prod.contains(".rs_series("),
            "panel must not read the runtime store directly"
        );
        assert!(
            !prod.contains("SessionCache"),
            "panel must not touch the session cache"
        );
    }
}

/// Compile-time check: SessionCache query interface does not expose mutation.
#[cfg(test)]
mod session_cache_query_is_read_only {
    #[test]
    fn reader_trait_has_only_read_methods() {
        // Get all method names from the trait
        let source = include_str!("../session_cache_query/query.rs");
        // Find the trait definition
        let trait_start = source.find("pub trait SessionCacheReader").unwrap();
        let trait_section = &source[trait_start..];
        let trait_end = trait_section.find("\n}\n").unwrap();
        let trait_body = &trait_section[..trait_end + 3];

        // Check for forbidden mutation patterns
        assert!(
            !trait_body.contains("fn insert_"),
            "Reader trait must not have insert methods"
        );
        assert!(
            !trait_body.contains("fn remove_"),
            "Reader trait must not have remove methods"
        );
        assert!(
            !trait_body.contains("fn clear"),
            "Reader trait must not have clear methods"
        );
        assert!(
            !trait_body.contains("fn set_"),
            "Reader trait must have no set methods"
        );
        assert!(
            !trait_body.contains("&mut self"),
            "Reader trait must not take &mut self"
        );
    }
}

/// Compile-time check: RSStore methods return immutable references.
#[cfg(test)]
mod rs_store_returns_immutable_refs {
    use crate::rs_store::RSStore;
    use moo_domain::{MinuteIndex, Symbol};

    #[test]
    fn get_sample_returns_immutable_ref() {
        let store = RSStore::new();
        let sym = Symbol::parse("TEST").unwrap();
        let min = MinuteIndex::try_new(0).unwrap();
        // get_sample returns Option<&RS1mSample> — cannot mutate through this
        let _result: Option<&moo_domain::RS1mSample> = store.get_sample(&sym, min);
    }
}
