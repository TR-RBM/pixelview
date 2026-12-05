pub struct Frame {
    pub width: u32,
    pub height: u32,
    /// refid: 55
    pub channels: u8,
    pub data: Vec<u8>,
    /// refid: 56
    pub delay_ms: u32,
}

impl Frame {
    pub fn bytes(&self) -> usize {
        self.data.len()
    }
}
