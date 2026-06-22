//! Centralized entry point for prost-generated OpenD protobuf modules.
//!
//! The Rust code is generated into Cargo OUT_DIR by build.rs and is not
//! checked in or copied into src/.

include!(concat!(env!("OUT_DIR"), "/generated_protos.rs"));
