//! Platform-independent Owl domain contracts.
//!
//! This crate is the source of truth for the command vocabulary shared by the
//! tray menu, shortcuts, IPC and automation surfaces.

pub mod actions;
pub mod after_capture;
pub mod annotation_presets;
pub mod audio_timing;
pub mod background_style;
pub mod blob_store;
pub mod capture_state;
pub mod clipboard_payload;
pub mod codec;
pub mod collage;
pub mod color_style;
pub mod deep_link;
pub mod derivative_cache;
pub mod diagnostics;
pub mod export_jobs;
pub mod export_save;
pub mod export_settings;
pub mod geometry;
pub mod history_query;
pub mod history_retention;
pub mod history_store;
pub mod image_compose;
pub mod image_transform;
pub mod media_quality;
pub mod ocr;
pub mod overlay_behavior;
pub mod owl_project;
pub mod pinned;
pub mod previous_area;
pub mod project_journal;
pub mod quick_access;
pub mod recording_preflight;
pub mod recording_project;
pub mod recording_signals;
pub mod recording_state;
pub mod scene;
pub mod settings;
pub mod shortcuts;
pub mod timer;
mod vector_raster;
pub mod vector_shapes;
pub mod window_recipes;
