use std::path::Path;

use crate::frame::Frame;
use crate::orient::Orient;

pub struct SaveRequest<'a> {
    pub path: &'a Path,
    /// refid: 7
    pub frames: &'a [Frame],
    /// refid: 8
    pub file_orient: Orient,
    /// refid: 9
    pub view_orient: Orient,
    /// refid: 10
    pub lut: Option<&'a [u8; 256]>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Saved {
    Unchanged,
    OrientationTag,
    Pixels,
}

pub fn save(_request: &SaveRequest) -> Result<Saved, String> {
    Err("Save is not supported yet".into())
}
