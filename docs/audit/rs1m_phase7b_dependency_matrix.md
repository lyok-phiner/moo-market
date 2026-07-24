# RS1m Phase 7.B — Dependency Matrix

| # | Source Module | Source Layer | Target Module | Target Layer | Type | Prod/Test | Evidence | Allowed | Verdict |
|---|--------------|-------------|--------------|-------------|------|-----------|----------|---------|---------|
| 1 | `opend_connection` | Connection | `transport` | Infrastructure | Rust import | Prod | `use crate::transport` | Allowed | PASS |
| 2 | `opend_connection` | Connection | `opend` | Infrastructure | Rust import | Prod | `use crate::opend::*` | Allowed | PASS |
| 3 | `opend_connection` | Connection | `config` | Infrastructure | Rust import | Prod | `use crate::MooConfig` | Allowed | PASS |
| 4 | `subscription` | Subscription | `domain` | Domain | Rust import | Prod | `use moo_domain::*` | Allowed | PASS |
| 5 | `opend_callback` | Callback | (standalone) | Callback | None | Prod | No lower/higher deps | Allowed | PASS |
| 6 | `normalizer` | Normalizer | (standalone) | Normalizer | None | Prod | No deps beyond std | Allowed | PASS |
| 7 | `bar_aggregator` | Aggregator | `normalizer` | Normalizer | Rust import | Prod | `use crate::normalizer::*` | Allowed | PASS |
| 8 | `bar_aggregator` | Aggregator | `moo_domain` | Domain | Rust import | Prod | `use moo_domain::*` | Allowed | PASS |
| 9 | `session_cache_ingestion` | Ingestion | `moo_domain` | Domain | Rust import | Prod | `use moo_domain::*` | Allowed | PASS |
| 10 | `session_cache_query` | Query | `moo_domain` | Domain | Rust import | Prod | `use moo_domain::*` | Allowed | PASS |
| 11 | `rs_pipeline` | RS Pipeline | `moo_domain` | Domain | Rust import | Prod | `use moo_domain::*` | Allowed | PASS |
| 12 | `rs_pipeline` | RS Pipeline | `session_cache_query` | Query | Rust import | Prod | `use crate::session_cache_query::*` | Allowed | PASS |
| 13 | `rs_store` | RS Store | `moo_domain` | Domain | Rust import | Prod | `use moo_domain::*` | Allowed | PASS |
| 14 | `rs_runtime` | RS Runtime | `rs_pipeline` | RS Pipeline | Rust import | Prod | `use crate::rs_pipeline::*` | Allowed | PASS |
| 15 | `rs_runtime` | RS Runtime | `rs_store` | RS Store | Rust import | Prod | `use crate::rs_store::*` | Allowed | PASS |
| 16 | `rs_runtime` | RS Runtime | `session_cache_query` | Query | Rust import | Prod | `use crate::session_cache_query::*` | Allowed | PASS |
| 17 | `tui_rs_data` | Data Provider | `rs_store` | RS Store | Rust import | Prod | `use crate::rs_store::*` | Allowed | PASS |
| 18 | `tui_rs_data` | Data Provider | `moo_domain` | Domain | Rust import | Prod | `use moo_domain::*` | Allowed | PASS |
| 19 | `tui_curve` | Curve Layout | `tui_rs_data` | Data Provider | Rust import | Prod | `use crate::tui_rs_data::*` | Allowed | PASS |
| 20 | `tui_renderer` | Renderer | `tui_curve` | Curve Layout | Rust import | Prod | `use crate::tui_curve::*` | Allowed | PASS |
| 21 | `tui::rs_widget` | Widget | `tui_renderer` | Renderer | Rust import | Prod | `use crate::tui_renderer::*` | Allowed | PASS |
| 22 | `tui::rs_widget` | Widget | `ratatui` | External | Cargo dep | Prod | `ratatui` in Cargo.toml | Allowed | PASS |
| 23 | `tui::screen` | Screen | `tui::rs_widget` | Widget | Rust import | Prod | `use crate::tui::rs_widget::*` | Allowed | PASS |
| 24 | `tui::screen` | Screen | `ratatui` | External | Cargo dep | Prod | `ratatui` in Cargo.toml | Allowed | PASS |
| 25 | `app::runtime` | Application | `bar_aggregator` | Aggregator | Rust import | Prod | `use crate::bar_aggregator::*` | Allowed | PASS |
| 26 | `app::runtime` | Application | `normalizer` | Normalizer | Rust import | Prod | `use crate::normalizer::*` | Allowed | PASS |
| 27 | `app::runtime` | Application | `session_cache_ingestion` | Ingestion | Rust import | Prod | `use crate::session_cache_ingestion::*` | Allowed | PASS |
| 28 | `app::runtime` | Application | `rs_pipeline` | RS Pipeline | Rust import | Prod | `use crate::rs_pipeline::*` | Allowed | PASS |
| 29 | `app::runtime` | Application | `rs_store` | RS Store | Rust import | Prod | `use crate::rs_store::*` | Allowed | PASS |
| 30 | `app::runtime` | Application | `tui_rs_data` | Data Provider | Rust import | Prod | `use crate::tui_rs_data::*` | Allowed | PASS |
| 31 | `app::runtime` | Application | `tui_curve` | Curve Layout | Rust import | Prod | `use crate::tui_curve::*` | Allowed | PASS |
| 32 | `app::runtime` | Application | `tui_renderer` | Renderer | Rust import | Prod | `use crate::tui_renderer::*` | Allowed | PASS |
| 33 | `app::runtime` | Application | `tui::rs_widget` | Widget | Rust import | Prod | `use crate::tui::rs_widget::*` | Allowed | PASS |
| 34 | `app::runtime` | Application | `tui::screen` | Screen | Rust import | Prod | `use crate::tui::screen::*` | Allowed | PASS |
| 35 | `app::runtime` | Application | `moo_domain` | Domain | Rust import | Prod | `use moo_domain::*` | Allowed | PASS |
