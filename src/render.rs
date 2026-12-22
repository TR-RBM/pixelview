use std::ops::Range;
use std::sync::OnceLock;

use crate::config::Background;
use crate::frame::Frame;
use crate::orient::Orient;
use crate::tone::Adjust;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Rect {
    pub x0: i32,
    pub y0: i32,
    pub x1: i32,
    pub y1: i32,
}

impl Rect {
    pub fn new(x: i32, y: i32, width: i32, height: i32) -> Rect {
        Rect { x0: x, y0: y, x1: x + width, y1: y + height }
    }

    pub fn width(self) -> i32 {
        self.x1 - self.x0
    }

    pub fn height(self) -> i32 {
        self.y1 - self.y0
    }

    pub fn is_empty(self) -> bool {
        self.x1 <= self.x0 || self.y1 <= self.y0
    }

    pub fn contains(self, x: f64, y: f64) -> bool {
        x >= f64::from(self.x0) && x < f64::from(self.x1) && y >= f64::from(self.y0) && y < f64::from(self.y1)
    }

    pub fn intersect(self, other: Rect) -> Rect {
        Rect {
            x0: self.x0.max(other.x0),
            y0: self.y0.max(other.y0),
            x1: self.x1.min(other.x1),
            y1: self.y1.min(other.y1),
        }
    }

    pub fn union(self, other: Rect) -> Rect {
        if self.is_empty() {
            return other;
        }
        if other.is_empty() {
            return self;
        }
        Rect {
            x0: self.x0.min(other.x0),
            y0: self.y0.min(other.y0),
            x1: self.x1.max(other.x1),
            y1: self.y1.max(other.y1),
        }
    }
}

/// refid: 69
pub struct Target<'a> {
    pub pixels: &'a mut [u32],
    pub width: usize,
    pub height: usize,
}

impl Target<'_> {
    pub fn bounds(&self) -> Rect {
        Rect { x0: 0, y0: 0, x1: self.width as i32, y1: self.height as i32 }
    }
}

/// refid: 70
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct View {
    pub scale: f64,
    pub x: f64,
    pub y: f64,
}

impl View {
    pub fn fit(image_width: u32, image_height: u32, window_width: u32, window_height: u32) -> View {
        let (iw, ih) = (f64::from(image_width.max(1)), f64::from(image_height.max(1)));
        let (ww, wh) = (f64::from(window_width), f64::from(window_height));
        let scale = (ww / iw).min(wh / ih);
        View { scale, x: (ww - iw * scale) / 2.0, y: (wh - ih * scale) / 2.0 }
    }

    pub fn centered(image_width: u32, image_height: u32, window_width: u32, window_height: u32, scale: f64) -> View {
        View {
            scale,
            x: (f64::from(window_width) - f64::from(image_width) * scale) / 2.0,
            y: (f64::from(window_height) - f64::from(image_height) * scale) / 2.0,
        }
    }

    /// refid: 71
    pub fn zoomed(self, scale: f64, anchor_x: f64, anchor_y: f64) -> View {
        let ratio = scale / self.scale;
        View { scale, x: anchor_x - (anchor_x - self.x) * ratio, y: anchor_y - (anchor_y - self.y) * ratio }
    }

    /// refid: 72
    pub fn covered(self, image_width: u32, image_height: u32) -> Rect {
        let edge = |start: f64, size: u32| {
            let from = (start - 0.5).ceil();
            let to = (start + f64::from(size) * self.scale - 0.5).ceil();
            (from.clamp(-1e9, 1e9) as i32, to.clamp(-1e9, 1e9) as i32)
        };
        let (x0, x1) = edge(self.x, image_width);
        let (y0, y1) = edge(self.y, image_height);
        Rect { x0, y0, x1, y1 }
    }
}

const LINEAR_STEPS: usize = 4096;

struct Gamma {
    to_linear: [f32; 256],
    from_linear: [u8; LINEAR_STEPS],
}

fn srgb_to_linear(value: f64) -> f64 {
    if value <= 0.04045 { value / 12.92 } else { ((value + 0.055) / 1.055).powf(2.4) }
}

fn linear_to_srgb(value: f64) -> f64 {
    if value <= 0.003_130_8 { value * 12.92 } else { 1.055 * value.powf(1.0 / 2.4) - 0.055 }
}

fn gamma() -> &'static Gamma {
    static GAMMA: OnceLock<Gamma> = OnceLock::new();
    GAMMA.get_or_init(|| {
        let mut gamma = Gamma { to_linear: [0.0; 256], from_linear: [0; LINEAR_STEPS] };
        for (index, entry) in gamma.to_linear.iter_mut().enumerate() {
            *entry = srgb_to_linear(index as f64 / 255.0) as f32;
        }
        for (index, entry) in gamma.from_linear.iter_mut().enumerate() {
            *entry = (linear_to_srgb(index as f64 / (LINEAR_STEPS - 1) as f64) * 255.0).round() as u8;
        }
        gamma
    })
}

/// refid: 73
pub fn blend_linear(under: u32, over: u32, coverage: u32) -> u32 {
    if coverage == 0 {
        return under;
    }
    if coverage >= 255 {
        return over & 0x00FF_FFFF;
    }
    let gamma = gamma();
    let weight = coverage as f32 / 255.0;
    let mut result = 0;
    for shift in [16, 8, 0] {
        let a = gamma.to_linear[((under >> shift) & 255) as usize];
        let b = gamma.to_linear[((over >> shift) & 255) as usize];
        let mixed = a + (b - a) * weight;
        result |= u32::from(gamma.from_linear[(mixed * (LINEAR_STEPS - 1) as f32 + 0.5) as usize]) << shift;
    }
    result
}

/// refid: 74
pub struct Tone {
    direct: [u8; 256],
    from_linear: [u8; LINEAR_STEPS],
    unchanged: bool,
}

impl Tone {
    pub fn new(adjust: Adjust) -> Tone {
        let direct = adjust.lut();
        let mut from_linear = [0; LINEAR_STEPS];
        for (entry, encoded) in from_linear.iter_mut().zip(gamma().from_linear.iter()) {
            *entry = direct[usize::from(*encoded)];
        }
        let unchanged = direct.iter().enumerate().all(|(index, value)| usize::from(*value) == index);
        Tone { direct, from_linear, unchanged }
    }
}

const CHECK_SIZE: i32 = 8;
const CHECK_DARK: u32 = 0x66;
const CHECK_LIGHT: u32 = 0x99;

#[derive(Clone, Copy)]
struct Backdrop(Background);

impl Backdrop {
    #[inline]
    fn gray_at(self, x: i32, y: i32) -> u32 {
        match self.0 {
            Background::Black => 0,
            Background::Gray => 0x80,
            Background::White => 0xFF,
            Background::Checkerboard => {
                if (x.div_euclid(CHECK_SIZE) + y.div_euclid(CHECK_SIZE)) & 1 == 0 { CHECK_LIGHT } else { CHECK_DARK }
            }
        }
    }

    /// refid: 75
    fn margin(self) -> u32 {
        match self.0 {
            Background::Black | Background::Checkerboard => 0,
            Background::Gray => 0x0080_8080,
            Background::White => 0x00FF_FFFF,
        }
    }
}

#[inline]
fn over(value: u32, alpha: u32, under: u32) -> u32 {
    (value * alpha + under * (255 - alpha) + 127) / 255
}

#[inline]
fn pack(red: u32, green: u32, blue: u32) -> u32 {
    (red << 16) | (green << 8) | blue
}

pub fn cores() -> usize {
    static CORES: OnceLock<usize> = OnceLock::new();
    *CORES.get_or_init(|| std::thread::available_parallelism().map_or(1, |count| count.get()))
}

/// refid: 76
const WORK_PER_THREAD: usize = 1 << 16;

/// refid: 317
const COPY_WORK: usize = 8;

/// refid: 77
fn split(range: Range<usize>, work: usize, job: impl Fn(Range<usize>) + Sync) {
    let threads = (work / WORK_PER_THREAD).clamp(1, cores()).min(range.len().max(1));
    if threads == 1 {
        job(range);
        return;
    }
    let step = range.len().div_ceil(threads);
    std::thread::scope(|scope| {
        let job = &job;
        let mut start = range.start;
        while start < range.end {
            let end = (start + step).min(range.end);
            if end == range.end {
                job(start..end);
            } else {
                scope.spawn(move || job(start..end));
            }
            start = end;
        }
    });
}

/// refid: 78
struct Shared {
    pixels: *mut u32,
    len: usize,
}

unsafe impl Sync for Shared {}

impl Shared {
    #[inline]
    fn put(&self, index: usize, value: u32) {
        assert!(index < self.len);
        unsafe { self.pixels.add(index).write(value) }
    }

    /// refid: 318
    #[expect(clippy::mut_from_ref, reason = "each thread of a draw asks for its own rows, so the slices never overlap")]
    fn run(&self, index: usize, length: usize) -> &mut [u32] {
        assert!(index + length <= self.len);
        unsafe { std::slice::from_raw_parts_mut(self.pixels.add(index), length) }
    }
}

pub fn fill(target: &mut Target, rect: Rect, colour: u32) {
    let rect = rect.intersect(target.bounds());
    if rect.is_empty() {
        return;
    }
    for y in rect.y0..rect.y1 {
        let row = y as usize * target.width;
        target.pixels[row + rect.x0 as usize..row + rect.x1 as usize].fill(colour);
    }
}

/// refid: 319
#[derive(Clone, Copy)]
pub enum Pixels<'a> {
    Bytes { data: &'a [u8], channels: u8 },
    Words { data: &'a [u32], stride: usize },
}

#[derive(Clone, Copy)]
pub struct Picture<'a> {
    pub width: u32,
    pub height: u32,
    pub pixels: Pixels<'a>,
}

impl<'a> Picture<'a> {
    pub fn of(frame: &'a Frame) -> Picture<'a> {
        Picture { width: frame.width, height: frame.height, pixels: Pixels::Bytes { data: &frame.data, channels: frame.channels } }
    }

    fn alpha(&self) -> bool {
        matches!(self.pixels, Pixels::Bytes { channels: 4, .. })
    }
}

pub struct Scene<'a> {
    pub picture: Picture<'a>,
    pub orient: Orient,
    pub view: View,
    pub tone: &'a Tone,
}

pub fn draw(target: &mut Target, clip: Rect, scene: Option<&Scene>, background: Background) {
    let clip = clip.intersect(target.bounds());
    if clip.is_empty() {
        return;
    }
    let backdrop = Backdrop(background);
    let Some(scene) = scene else {
        fill(target, clip, backdrop.margin());
        return;
    };
    let (shown_w, shown_h) = scene.orient.shown_size(scene.picture.width, scene.picture.height);
    let image = scene.view.covered(shown_w, shown_h).intersect(clip);
    if image.is_empty() {
        fill(target, clip, backdrop.margin());
        return;
    }
    let margin = backdrop.margin();
    fill(target, Rect { y1: image.y0, ..clip }, margin);
    fill(target, Rect { y0: image.y1, ..clip }, margin);
    fill(target, Rect { x0: clip.x0, y0: image.y0, x1: image.x0, y1: image.y1 }, margin);
    fill(target, Rect { x0: image.x1, y0: image.y0, x1: clip.x1, y1: image.y1 }, margin);
    if scene.view.scale >= 1.0 {
        draw_nearest(target, image, scene, backdrop);
    } else {
        draw_averaged(target, image, scene, backdrop);
    }
}

type Spans = Vec<(f64, f64)>;

/// refid: 79
fn spans(view: View, area: Rect, shown_w: u32, shown_h: u32) -> (Spans, Spans) {
    let span = |from: i32, to: i32, origin: f64, size: u32| -> Spans {
        (from..to)
            .map(|pixel| {
                let start = ((f64::from(pixel) - origin) / view.scale).clamp(0.0, f64::from(size));
                let end = ((f64::from(pixel) + 1.0 - origin) / view.scale).clamp(0.0, f64::from(size));
                (start, end)
            })
            .collect()
    };
    (span(area.x0, area.x1, view.x, shown_w), span(area.y0, area.y1, view.y, shown_h))
}

fn flipped(spans: Spans, flip: bool, size: u32) -> Spans {
    if !flip {
        return spans;
    }
    spans.into_iter().map(|(start, end)| (f64::from(size) - end, f64::from(size) - start)).collect()
}

/// refid: 80
#[inline]
fn window_index(area: Rect, width: usize, transpose: bool, along: usize, across: usize) -> (usize, i32, i32) {
    let (x, y) = if transpose {
        (area.x0 + across as i32, area.y0 + along as i32)
    } else {
        (area.x0 + along as i32, area.y0 + across as i32)
    };
    (y as usize * width + x as usize, x, y)
}

/// refid: 81
fn draw_nearest(target: &mut Target, area: Rect, scene: &Scene, backdrop: Backdrop) {
    let frame = scene.picture;
    let (shown_w, shown_h) = scene.orient.shown_size(frame.width, frame.height);
    let (columns, rows) = spans(scene.view, area, shown_w, shown_h);
    let columns = flipped(columns, scene.orient.flip_x, shown_w);
    let rows = flipped(rows, scene.orient.flip_y, shown_h);
    let centre = |spans: &[(f64, f64)], size: u32| -> Vec<usize> {
        spans.iter().map(|(start, end)| (((start + end) / 2.0) as usize).min(size as usize - 1)).collect()
    };
    let (stored_x, stored_y) = if scene.orient.transpose {
        (centre(&rows, frame.width), centre(&columns, frame.height))
    } else {
        (centre(&columns, frame.width), centre(&rows, frame.height))
    };
    let lut = &scene.tone.direct;
    let width = target.width;
    let transpose = scene.orient.transpose;
    let shared = Shared { pixels: target.pixels.as_mut_ptr(), len: target.pixels.len() };
    let work = stored_x.len() * stored_y.len();
    let (data, channels) = match frame.pixels {
        Pixels::Bytes { data, channels } => (data, usize::from(channels)),
        Pixels::Words { data, stride } => {
            // refid: 320
            let in_order = !transpose && stored_x.windows(2).all(|pair| pair[1] == pair[0] + 1);
            let unchanged = scene.tone.unchanged;
            let work = if in_order { work / COPY_WORK } else { work };
            split(0..stored_y.len(), work, |part| {
                for across in part {
                    let row = &data[stored_y[across] * stride..][..frame.width as usize];
                    if in_order {
                        let source = &row[stored_x[0]..][..stored_x.len()];
                        let (index, _, _) = window_index(area, width, transpose, 0, across);
                        let target = shared.run(index, source.len());
                        if unchanged {
                            for (pixel, value) in target.iter_mut().zip(source) {
                                *pixel = value & 0x00FF_FFFF;
                            }
                        } else {
                            for (pixel, value) in target.iter_mut().zip(source) {
                                let value = *value as usize;
                                *pixel = pack(u32::from(lut[(value >> 16) & 255]), u32::from(lut[(value >> 8) & 255]), u32::from(lut[value & 255]));
                            }
                        }
                        continue;
                    }
                    for (along, source_x) in stored_x.iter().enumerate() {
                        let pixel = row[*source_x] as usize;
                        let (index, _, _) = window_index(area, width, transpose, along, across);
                        let (red, green, blue) = (lut[(pixel >> 16) & 255], lut[(pixel >> 8) & 255], lut[pixel & 255]);
                        shared.put(index, pack(u32::from(red), u32::from(green), u32::from(blue)));
                    }
                }
            });
            return;
        }
    };
    let stride = frame.width as usize * channels;
    split(0..stored_y.len(), work, |part| {
        for across in part {
            let row = &data[stored_y[across] * stride..][..stride];
            for (along, source_x) in stored_x.iter().enumerate() {
                let pixel = &row[source_x * channels..][..channels];
                let (index, x, y) = window_index(area, width, transpose, along, across);
                let (red, green, blue) =
                    (u32::from(lut[usize::from(pixel[0])]), u32::from(lut[usize::from(pixel[1])]), u32::from(lut[usize::from(pixel[2])]));
                let value = if channels == 4 {
                    let alpha = u32::from(pixel[3]);
                    let under = backdrop.gray_at(x, y);
                    pack(over(red, alpha, under), over(green, alpha, under), over(blue, alpha, under))
                } else {
                    pack(red, green, blue)
                };
                shared.put(index, value);
            }
        }
    });
}

/// refid: 82
#[derive(Clone, Copy)]
struct Cell {
    first: usize,
    last: usize,
    first_weight: f32,
    last_weight: f32,
    total: f32,
}

fn cells(spans: &[(f64, f64)], size: u32) -> Vec<Cell> {
    let limit = size as usize - 1;
    spans
        .iter()
        .map(|&(start, end)| {
            let first = (start.floor() as usize).min(limit);
            let last = ((end.ceil() as usize).max(first + 1) - 1).min(limit);
            let total = (end - start).max(f64::MIN_POSITIVE);
            if first == last {
                Cell { first, last, first_weight: total as f32, last_weight: 0.0, total: total as f32 }
            } else {
                let first_weight = (first as f64 + 1.0 - start) as f32;
                let last_weight = (end - last as f64) as f32;
                Cell { first, last, first_weight, last_weight, total: total as f32 }
            }
        })
        .collect()
}

/// refid: 83
fn draw_averaged(target: &mut Target, area: Rect, scene: &Scene, backdrop: Backdrop) {
    let frame = scene.picture;
    let (shown_w, shown_h) = scene.orient.shown_size(frame.width, frame.height);
    let (columns, rows) = spans(scene.view, area, shown_w, shown_h);
    let columns = flipped(columns, scene.orient.flip_x, shown_w);
    let rows = flipped(rows, scene.orient.flip_y, shown_h);
    let (along_cells, across_cells) = if scene.orient.transpose {
        (cells(&rows, frame.width), cells(&columns, frame.height))
    } else {
        (cells(&columns, frame.width), cells(&rows, frame.height))
    };
    let alpha = frame.alpha();
    let row_length = frame.width as usize;
    let gamma = gamma();
    let to_linear = &gamma.to_linear;
    let encode = &scene.tone.from_linear;
    let width = target.width;
    let transpose = scene.orient.transpose;
    let shared = Shared { pixels: target.pixels.as_mut_ptr(), len: target.pixels.len() };
    let rows_read: usize = across_cells.iter().map(|cell| cell.last - cell.first + 1).sum();
    let columns_read: usize = along_cells.iter().map(|cell| cell.last - cell.first + 1).sum();
    let top = (LINEAR_STEPS - 1) as f32;
    split(0..across_cells.len(), rows_read * columns_read, |part| {
        let mut sums = vec![[0f32; 4]; along_cells.len()];
        for across in part {
            let band = across_cells[across];
            sums.fill([0.0; 4]);
            for source_y in band.first..=band.last {
                let row_weight = if source_y == band.first {
                    band.first_weight
                } else if source_y == band.last {
                    band.last_weight
                } else {
                    1.0
                };
                match frame.pixels {
                    Pixels::Bytes { data, channels: 4 } => {
                        let row = &data[source_y * row_length * 4..][..row_length * 4];
                        for (sum, cell) in sums.iter_mut().zip(&along_cells) {
                            let mut part = [0f32; 4];
                            let mut add = |source_x: usize, weight: f32| {
                                let pixel = &row[source_x * 4..][..4];
                                let alpha = weight * f32::from(pixel[3]);
                                part[0] += alpha * to_linear[usize::from(pixel[0])];
                                part[1] += alpha * to_linear[usize::from(pixel[1])];
                                part[2] += alpha * to_linear[usize::from(pixel[2])];
                                part[3] += alpha;
                            };
                            add(cell.first, cell.first_weight);
                            if cell.last > cell.first {
                                for source_x in cell.first + 1..cell.last {
                                    add(source_x, 1.0);
                                }
                                add(cell.last, cell.last_weight);
                            }
                            for (total, value) in sum.iter_mut().zip(part) {
                                *total += row_weight * value;
                            }
                        }
                    }
                    Pixels::Bytes { data, .. } => {
                        let row = &data[source_y * row_length * 3..][..row_length * 3];
                        for (sum, cell) in sums.iter_mut().zip(&along_cells) {
                            let first = &row[cell.first * 3..][..3];
                            let mut part = [
                                cell.first_weight * to_linear[usize::from(first[0])],
                                cell.first_weight * to_linear[usize::from(first[1])],
                                cell.first_weight * to_linear[usize::from(first[2])],
                            ];
                            if cell.last > cell.first {
                                for pixel in row[(cell.first + 1) * 3..cell.last * 3].chunks_exact(3) {
                                    part[0] += to_linear[usize::from(pixel[0])];
                                    part[1] += to_linear[usize::from(pixel[1])];
                                    part[2] += to_linear[usize::from(pixel[2])];
                                }
                                let last = &row[cell.last * 3..][..3];
                                part[0] += cell.last_weight * to_linear[usize::from(last[0])];
                                part[1] += cell.last_weight * to_linear[usize::from(last[1])];
                                part[2] += cell.last_weight * to_linear[usize::from(last[2])];
                            }
                            sum[0] += row_weight * part[0];
                            sum[1] += row_weight * part[1];
                            sum[2] += row_weight * part[2];
                        }
                    }
                    Pixels::Words { data, stride } => {
                        let row = &data[source_y * stride..][..row_length];
                        let linear = |pixel: u32, shift: u32| to_linear[((pixel >> shift) & 255) as usize];
                        for (sum, cell) in sums.iter_mut().zip(&along_cells) {
                            let first = row[cell.first];
                            let mut part = [
                                cell.first_weight * linear(first, 16),
                                cell.first_weight * linear(first, 8),
                                cell.first_weight * linear(first, 0),
                            ];
                            if cell.last > cell.first {
                                for &pixel in &row[cell.first + 1..cell.last] {
                                    part[0] += linear(pixel, 16);
                                    part[1] += linear(pixel, 8);
                                    part[2] += linear(pixel, 0);
                                }
                                let last = row[cell.last];
                                part[0] += cell.last_weight * linear(last, 16);
                                part[1] += cell.last_weight * linear(last, 8);
                                part[2] += cell.last_weight * linear(last, 0);
                            }
                            sum[0] += row_weight * part[0];
                            sum[1] += row_weight * part[1];
                            sum[2] += row_weight * part[2];
                        }
                    }
                }
            }
            for (along, (sum, cell)) in sums.iter().zip(&along_cells).enumerate() {
                let (index, x, y) = window_index(area, width, transpose, along, across);
                let area_weight = cell.total * band.total;
                let value = if alpha {
                    let alpha_sum = sum[3];
                    if alpha_sum <= 0.0 {
                        let under = backdrop.gray_at(x, y);
                        pack(under, under, under)
                    } else {
                        let scale = top / alpha_sum;
                        let colour = |value: f32| u32::from(encode[((value * scale + 0.5) as usize).min(LINEAR_STEPS - 1)]);
                        let alpha = ((alpha_sum / area_weight + 0.5) as u32).min(255);
                        let under = backdrop.gray_at(x, y);
                        pack(over(colour(sum[0]), alpha, under), over(colour(sum[1]), alpha, under), over(colour(sum[2]), alpha, under))
                    }
                } else {
                    let scale = top / area_weight;
                    let colour = |value: f32| u32::from(encode[((value * scale + 0.5) as usize).min(LINEAR_STEPS - 1)]);
                    pack(colour(sum[0]), colour(sum[1]), colour(sum[2]))
                };
                shared.put(index, value);
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn render(frame: &Frame, orient: Orient, view: View, width: usize, height: usize, background: Background) -> Vec<u32> {
        let mut pixels = vec![0x00AB_CDEF; width * height];
        let tone = Tone::new(Adjust::default());
        let scene = Scene { picture: Picture::of(frame), orient, view, tone: &tone };
        let mut target = Target { pixels: &mut pixels, width, height };
        let clip = target.bounds();
        draw(&mut target, clip, Some(&scene), background);
        pixels
    }

    fn gradient(width: u32, height: u32, channels: u8) -> Frame {
        let mut data = Vec::new();
        for y in 0..height {
            for x in 0..width {
                data.extend_from_slice(&[(x * 7 % 256) as u8, (y * 5 % 256) as u8, ((x + y) * 3 % 256) as u8]);
                if channels == 4 {
                    data.push(255);
                }
            }
        }
        Frame { width, height, channels, data, delay_ms: 0 }
    }

    fn stored_pixel(frame: &Frame, x: u32, y: u32) -> u32 {
        let offset = (y * frame.width + x) as usize * usize::from(frame.channels);
        pack(u32::from(frame.data[offset]), u32::from(frame.data[offset + 1]), u32::from(frame.data[offset + 2]))
    }

    #[test]
    fn gamma_tables_round_trip() {
        let gamma = gamma();
        for value in 0..256usize {
            let index = (gamma.to_linear[value] * (LINEAR_STEPS - 1) as f32 + 0.5) as usize;
            assert_eq!(usize::from(gamma.from_linear[index]), value);
        }
    }

    #[test]
    fn full_size_view_copies_pixels_in_every_orientation() {
        let frame = gradient(7, 5, 3);
        for exif in 1..=8 {
            let orient = Orient::from_exif(exif);
            let (shown_w, shown_h) = orient.shown_size(frame.width, frame.height);
            let view = View { scale: 1.0, x: 0.0, y: 0.0 };
            let pixels = render(&frame, orient, view, shown_w as usize, shown_h as usize, Background::Black);
            for y in 0..shown_h {
                for x in 0..shown_w {
                    let (stored_x, stored_y) = orient.to_stored(x, y, frame.width, frame.height);
                    assert_eq!(pixels[(y * shown_w + x) as usize], stored_pixel(&frame, stored_x, stored_y), "exif {exif} at {x},{y}");
                }
            }
        }
    }

    #[test]
    fn enlarged_view_repeats_pixels() {
        let frame = gradient(3, 2, 3);
        let view = View { scale: 4.0, x: 0.0, y: 0.0 };
        let pixels = render(&frame, Orient::NORMAL, view, 12, 8, Background::Black);
        for y in 0..8u32 {
            for x in 0..12u32 {
                assert_eq!(pixels[(y * 12 + x) as usize], stored_pixel(&frame, x / 4, y / 4));
            }
        }
    }

    #[test]
    fn halved_view_averages_in_linear_light() {
        let mut data = Vec::new();
        for y in 0..4 {
            for x in 0..4 {
                let value = if (x + y) % 2 == 0 { 255 } else { 0 };
                data.extend_from_slice(&[value, value, value]);
            }
        }
        let frame = Frame { width: 4, height: 4, channels: 3, data, delay_ms: 0 };
        for exif in 1..=8 {
            let view = View { scale: 0.5, x: 0.0, y: 0.0 };
            let pixels = render(&frame, Orient::from_exif(exif), view, 2, 2, Background::Black);
            assert!(pixels.iter().all(|pixel| *pixel == 0x00BC_BCBC), "exif {exif}: {pixels:x?}");
        }
    }

    #[test]
    fn reduced_view_keeps_a_flat_colour_in_every_orientation_and_scale() {
        let data: Vec<u8> = std::iter::repeat_n([40u8, 120, 200], 13 * 9).flatten().collect();
        let frame = Frame { width: 13, height: 9, channels: 3, data, delay_ms: 0 };
        for exif in 1..=8 {
            for scale in [0.9, 0.5, 0.37, 0.11, 0.05] {
                let view = View { scale, x: 1.3, y: 0.6 };
                let pixels = render(&frame, Orient::from_exif(exif), view, 16, 16, Background::Black);
                let orient = Orient::from_exif(exif);
                let (shown_w, shown_h) = orient.shown_size(13, 9);
                let covered = view.covered(shown_w, shown_h);
                for y in 0..16 {
                    for x in 0..16 {
                        let inside = covered.contains(f64::from(x), f64::from(y));
                        let expected = if inside { 0x0028_78C8 } else { 0 };
                        assert_eq!(pixels[(y * 16 + x) as usize], expected, "exif {exif} scale {scale} at {x},{y}");
                    }
                }
            }
        }
    }

    #[test]
    fn reduced_view_matches_a_plain_average() {
        let frame = gradient(64, 48, 3);
        let scale = 0.3;
        for exif in 1..=8 {
            let orient = Orient::from_exif(exif);
            let (shown_w, shown_h) = orient.shown_size(frame.width, frame.height);
            let view = View { scale, x: 0.0, y: 0.0 };
            let (width, height) = ((f64::from(shown_w) * scale) as usize, (f64::from(shown_h) * scale) as usize);
            let pixels = render(&frame, orient, view, width, height, Background::Black);
            for y in 0..height {
                for x in 0..width {
                    let mut sums = [0f64; 3];
                    let mut weight_sum = 0.0;
                    let (u0, u1) = (x as f64 / scale, (x as f64 + 1.0) / scale);
                    let (v0, v1) = (y as f64 / scale, (y as f64 + 1.0) / scale);
                    for v in v0.floor() as u32..(v1.ceil() as u32).min(shown_h) {
                        for u in u0.floor() as u32..(u1.ceil() as u32).min(shown_w) {
                            let weight_u = (f64::from(u) + 1.0).min(u1) - f64::from(u).max(u0);
                            let weight_v = (f64::from(v) + 1.0).min(v1) - f64::from(v).max(v0);
                            let (stored_x, stored_y) = orient.to_stored(u, v, frame.width, frame.height);
                            let pixel = stored_pixel(&frame, stored_x, stored_y);
                            for (channel, shift) in [16, 8, 0].into_iter().enumerate() {
                                sums[channel] += weight_u * weight_v * srgb_to_linear(f64::from((pixel >> shift) & 255) / 255.0);
                            }
                            weight_sum += weight_u * weight_v;
                        }
                    }
                    let got = pixels[y * width + x];
                    for (channel, shift) in [16, 8, 0].into_iter().enumerate() {
                        let expected = linear_to_srgb(sums[channel] / weight_sum) * 255.0;
                        let value = f64::from((got >> shift) & 255);
                        assert!((value - expected).abs() <= 1.0, "exif {exif} at {x},{y}: {value} against {expected}");
                    }
                }
            }
        }
    }

    #[test]
    fn alpha_blends_over_the_background() {
        let frame = Frame { width: 1, height: 1, channels: 4, data: vec![200, 100, 0, 128], delay_ms: 0 };
        let view = View { scale: 1.0, x: 0.0, y: 0.0 };
        assert_eq!(render(&frame, Orient::NORMAL, view, 1, 1, Background::Black), [pack(100, 50, 0)]);
        assert_eq!(render(&frame, Orient::NORMAL, view, 1, 1, Background::White), [pack(227, 177, 127)]);
        let clear = Frame { width: 1, height: 1, channels: 4, data: vec![200, 100, 0, 0], delay_ms: 0 };
        assert_eq!(render(&clear, Orient::NORMAL, view, 1, 1, Background::Gray), [0x0080_8080]);
        let solid = Frame { width: 1, height: 1, channels: 4, data: vec![200, 100, 0, 255], delay_ms: 0 };
        assert_eq!(render(&solid, Orient::NORMAL, view, 1, 1, Background::White), [pack(200, 100, 0)]);
    }

    #[test]
    fn reduced_alpha_ignores_the_colour_of_clear_pixels() {
        let data = vec![255, 0, 0, 255, 0, 255, 0, 0, 0, 255, 0, 0, 255, 0, 0, 255];
        let frame = Frame { width: 2, height: 2, channels: 4, data, delay_ms: 0 };
        let view = View { scale: 0.5, x: 0.0, y: 0.0 };
        assert_eq!(render(&frame, Orient::NORMAL, view, 1, 1, Background::Black), [pack(128, 0, 0)]);
        assert_eq!(render(&frame, Orient::NORMAL, view, 1, 1, Background::White), [pack(255, 127, 127)]);
    }

    #[test]
    fn margin_is_filled_and_outside_is_untouched() {
        let frame = gradient(2, 2, 3);
        let view = View::fit(2, 2, 6, 2);
        let pixels = render(&frame, Orient::NORMAL, view, 6, 2, Background::White);
        assert_eq!(pixels[0], 0x00FF_FFFF);
        assert_eq!(pixels[5], 0x00FF_FFFF);
        assert_eq!(pixels[2], stored_pixel(&frame, 0, 0));
        let mut pixels = vec![0x0012_3456; 16];
        let tone = Tone::new(Adjust::default());
        let scene = Scene { picture: Picture::of(&frame), orient: Orient::NORMAL, view: View { scale: 1.0, x: 0.0, y: 0.0 }, tone: &tone };
        let mut target = Target { pixels: &mut pixels, width: 4, height: 4 };
        draw(&mut target, Rect::new(0, 0, 2, 1), Some(&scene), Background::Black);
        assert_eq!(pixels[0], stored_pixel(&frame, 0, 0));
        assert_eq!(pixels[2], 0x0012_3456);
        assert_eq!(pixels[4], 0x0012_3456);
    }

    #[test]
    fn view_fit_and_zoom() {
        let view = View::fit(400, 100, 200, 200);
        assert_eq!(view, View { scale: 0.5, x: 0.0, y: 75.0 });
        let small = View::fit(10, 20, 200, 100);
        assert_eq!(small, View { scale: 5.0, x: 75.0, y: 0.0 });
        let zoomed = view.zoomed(2.0, 60.0, 90.0);
        let before = ((60.0 - view.x) / view.scale, (90.0 - view.y) / view.scale);
        let after = ((60.0 - zoomed.x) / zoomed.scale, (90.0 - zoomed.y) / zoomed.scale);
        assert_eq!(before, after);
    }

    #[test]
    fn video_words_draw_like_image_bytes() {
        let frame = gradient(37, 23, 3);
        let stride = 40;
        let mut words = vec![0xFF00_FF00; stride * frame.height as usize];
        for y in 0..frame.height {
            for x in 0..frame.width {
                words[y as usize * stride + x as usize] = stored_pixel(&frame, x, y) | 0xFF00_0000;
            }
        }
        let word_picture = Picture { width: frame.width, height: frame.height, pixels: Pixels::Words { data: &words, stride } };
        let adjusted = Tone::new(Adjust { brightness: 20, contrast: -30, invert: true });
        let plain = Tone::new(Adjust::default());
        assert!(plain.unchanged && !adjusted.unchanged);
        for (exif, tone) in (1..=8).flat_map(|exif| [(exif, &adjusted), (exif, &plain)]) {
            for scale in [3.0, 1.0, 0.7, 0.31] {
                let orient = Orient::from_exif(exif);
                let view = View { scale, x: 2.4, y: -1.2 };
                let draw_with = |picture: Picture| {
                    let mut pixels = vec![0x00AB_CDEF; 48 * 40];
                    let scene = Scene { picture, orient, view, tone };
                    let mut target = Target { pixels: &mut pixels, width: 48, height: 40 };
                    let clip = target.bounds();
                    draw(&mut target, clip, Some(&scene), Background::Gray);
                    pixels
                };
                assert!(draw_with(word_picture) == draw_with(Picture::of(&frame)), "exif {exif} scale {scale}");
            }
        }
    }

    fn noise(width: u32, height: u32, channels: u8) -> Frame {
        let mut random = fastrand::Rng::with_seed(7);
        let data = (0..width as usize * height as usize * usize::from(channels)).map(|_| random.u8(..)).collect();
        Frame { width, height, channels, data, delay_ms: 0 }
    }

    /// Prints how long draw takes for photo and video sizes in a 1920 x 1080 window: the median,
    /// the minimum and the maximum of 31 runs after 5 runs to warm up, and the mean with its
    /// standard error. Run it with `cargo test --release measure_draw -- --ignored --nocapture`.
    #[test]
    #[ignore = "measures the speed of draw; run in release with --nocapture"]
    fn measure_draw() {
        const WARM_UP: usize = 5;
        const RUNS: usize = 31;
        let (width, height) = (1920, 1080);
        let photo = noise(8160, 6120, 3);
        let medium = noise(4000, 3000, 3);
        let clear = noise(4000, 3000, 4);
        let screen = noise(1920, 1080, 3);
        let small = noise(640, 360, 3);
        let words: Vec<u32> = noise(1920, 1080, 4).data.chunks_exact(4).map(|pixel| u32::from_le_bytes(pixel.try_into().unwrap())).collect();
        let video = Picture { width: 1920, height: 1080, pixels: Pixels::Words { data: &words, stride: 1920 } };
        let fit = |picture: &Picture| View::fit(picture.width, picture.height, width, height);
        let cases = [
            ("8160 x 6120 rgb, fit", Picture::of(&photo), Orient::NORMAL),
            ("4000 x 3000 rgb, fit", Picture::of(&medium), Orient::NORMAL),
            ("4000 x 3000 rgb, fit, exif 6", Picture::of(&medium), Orient::from_exif(6)),
            ("4000 x 3000 rgba, fit", Picture::of(&clear), Orient::NORMAL),
            ("1920 x 1080 rgb, 100 %", Picture::of(&screen), Orient::NORMAL),
            ("640 x 360 rgb, 300 %", Picture::of(&small), Orient::NORMAL),
            ("1920 x 1080 video, 100 %", video, Orient::NORMAL),
        ];
        let tone = Tone::new(Adjust::default());
        let mut pixels = vec![0u32; width as usize * height as usize];
        println!("{:30} {:>9} {:>9} {:>9} {:>17}  runs", "case", "median ms", "min ms", "max ms", "mean ms");
        for (name, picture, orient) in cases {
            let (shown_w, shown_h) = orient.shown_size(picture.width, picture.height);
            let view = if picture.width == 640 { View::centered(shown_w, shown_h, width, height, 3.0) } else { fit(&Picture { width: shown_w, height: shown_h, ..picture }) };
            let scene = Scene { picture, orient, view, tone: &tone };
            let mut times = Vec::with_capacity(RUNS);
            for run in 0..WARM_UP + RUNS {
                let mut target = Target { pixels: &mut pixels, width: width as usize, height: height as usize };
                let clip = target.bounds();
                let started = std::time::Instant::now();
                draw(&mut target, clip, Some(std::hint::black_box(&scene)), Background::Checkerboard);
                std::hint::black_box(&mut pixels);
                if run >= WARM_UP {
                    times.push(started.elapsed().as_secs_f64() * 1e3);
                }
            }
            let mean = times.iter().sum::<f64>() / RUNS as f64;
            let spread = (times.iter().map(|time| (time - mean).powi(2)).sum::<f64>() / (RUNS - 1) as f64).sqrt();
            times.sort_by(f64::total_cmp);
            println!(
                "{name:30} {:9.3} {:9.3} {:9.3} {mean:9.3} ± {:5.3}  {RUNS}",
                times[RUNS / 2],
                times[0],
                times[RUNS - 1],
                spread / (RUNS as f64).sqrt()
            );
        }
    }

    #[test]
    fn threads_cover_every_pixel() {
        let frame = gradient(1200, 900, 3);
        for exif in [1, 6] {
            let orient = Orient::from_exif(exif);
            let (shown_w, shown_h) = orient.shown_size(frame.width, frame.height);
            let view = View { scale: 0.5, x: 0.0, y: 0.0 };
            let (width, height) = (shown_w as usize / 2, shown_h as usize / 2);
            let pixels = render(&frame, orient, view, width, height, Background::Black);
            assert!(pixels.iter().all(|pixel| *pixel != 0x00AB_CDEF));
        }
    }
}
