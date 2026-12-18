//! Direkte Windows-Aufrufe für Geräte, die nicht über HID laufen.
//! Unter anderen Systemen liefern alle Funktionen leere Listen oder Fehler, damit der Rest der App baut.

pub mod audio;
pub mod ddc;
pub mod xinput;

#[cfg(windows)]
mod com;
