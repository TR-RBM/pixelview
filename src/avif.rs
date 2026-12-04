use std::path::Path;

use crate::frame::Frame;
use crate::orient::Orient;

pub struct AvifInfo {
    pub width: u32,
    pub height: u32,
    pub animated: bool,
    pub orient: Orient,
}

pub fn probe(_path: &Path) -> Result<AvifInfo, String> {
    Err("AVIF is not supported yet".into())
}

pub fn decode_sequence(_path: &Path, _sink: &mut dyn FnMut(Frame) -> bool) -> Result<(), String> {
    Err("AVIF is not supported yet".into())
}
