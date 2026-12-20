//! First regular spatial leaf. World and screen coordinates are logical points.
//! No renderer, providers or filesystem. Half-open bounds agree with hit testing.
use std::ops::{Add, Mul, Sub};

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Point(pub f64, pub f64);
impl Add for Point {
    type Output = Self;

    fn add(self, rhs: Self) -> Self {
        Self(self.0 + rhs.0, self.1 + rhs.1)
    }
}
impl Sub for Point {
    type Output = Self;

    fn sub(self, rhs: Self) -> Self {
        Self(self.0 - rhs.0, self.1 - rhs.1)
    }
}
impl Mul<f64> for Point {
    type Output = Self;

    fn mul(self, scale: f64) -> Self {
        Self(self.0 * scale, self.1 * scale)
    }
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Camera {
    pub origin: Point,
    pub extent: Point,
    pub scale: f64,
}

impl Camera {
    pub fn screen(&self, world: Point) -> Point {
        (world - self.origin) * self.scale
    }

    pub fn world(&self, screen: Point) -> Point {
        self.origin + screen * (1.0 / self.scale)
    }

    pub fn pin(&mut self, world: Point, screen: Point) {
        self.origin = world - screen * (1.0 / self.scale);
    }

    pub fn zoom(&mut self, pointer: Point, factor: f64) {
        if !factor.is_finite() || factor <= 0.0 {
            return;
        }
        let world = self.world(pointer);
        self.scale = (self.scale * factor).clamp(0.25, 32.0);
        self.pin(world, pointer);
    }

    pub fn resize(&mut self, extent: Point) {
        let center = self.world(self.extent * 0.5);
        self.extent = extent;
        self.pin(center, extent * 0.5);
    }
}

pub(super) struct Grid {
    pub columns: usize,
    pub pitch: Point,
}

impl Grid {
    pub fn position(&self, index: usize, uv: Point) -> Point {
        Point(
            ((index % self.columns) as f64 + uv.0) * self.pitch.0,
            ((index / self.columns) as f64 + uv.1) * self.pitch.1,
        )
    }

    pub fn hit(&self, p: Point, count: usize) -> Option<usize> {
        if !(p.0 >= 0.0 && p.1 >= 0.0) {
            return None;
        }
        let x = (p.0 / self.pitch.0) as usize;
        let y = (p.1 / self.pitch.1) as usize;
        if x >= self.columns || y >= count.div_ceil(self.columns) {
            return None;
        }
        let index = y * self.columns + x;
        (index < count).then_some(index)
    }

    /// Intersect the viewport before walking rows. Do not even visit the
    /// intervening off-screen columns, including on a long diagonal fling.
    pub fn visible(&self, camera: Camera, count: usize) -> impl Iterator<Item = usize> {
        let lo = camera.origin;
        let hi = camera.world(camera.extent);
        let x0 = (lo.0 / self.pitch.0).floor() as usize;
        let x1 = ((hi.0 / self.pitch.0).ceil() as usize).min(self.columns);
        let y0 = (lo.1 / self.pitch.1).floor() as usize;
        let y1 = ((hi.1 / self.pitch.1).ceil() as usize).min(count.div_ceil(self.columns));
        let columns = self.columns;
        (y0..y1).flat_map(move |y| {
            let start = y * columns;
            start + x0.min(columns)..(start + x1).min(count)
        })
    }
}
