mod printers;

pub use printers::PrinterPreset;

pub mod inner {
    pub use super::printers::parse as printers;
}
