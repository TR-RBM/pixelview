use std::path::Path;

use crate::orient::Orient;
use crate::tone::Adjust;

pub struct SaveRequest<'a> {
    pub path: &'a Path,
    /// refid: 44
    pub file_orient: Orient,
    /// refid: 45
    pub view_orient: Orient,
    pub adjust: Adjust,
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
