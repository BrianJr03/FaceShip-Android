//! The upscaling networks, recognised from the names of their weights.

mod compact;
mod dat;
mod esrgan;
mod layers;

use crate::weights::Weights;
use burn::tensor::{Device, Tensor};

pub enum Net {
    Compact(compact::Compact),
    Esrgan(esrgan::Esrgan),
    Dat(dat::Dat),
}

impl Net {
    pub fn load(w: &Weights, device: &Device) -> Result<Net, String> {
        if dat::Dat::detect(w) {
            Ok(Net::Dat(dat::Dat::load(w, device)?))
        } else if esrgan::Esrgan::detect(w) {
            Ok(Net::Esrgan(esrgan::Esrgan::load(w, device)?))
        } else if compact::Compact::detect(w) {
            Ok(Net::Compact(compact::Compact::load(w, device)?))
        } else {
            Err("not a model this tool knows (DAT, ESRGAN or Real-ESRGAN Compact)".into())
        }
    }

    pub fn kind(&self) -> &'static str {
        match self {
            Net::Compact(_) => "Real-ESRGAN Compact",
            Net::Esrgan(_) => "ESRGAN",
            Net::Dat(_) => "DAT",
        }
    }

    pub fn scale(&self) -> usize {
        match self {
            Net::Compact(n) => n.scale(),
            Net::Esrgan(_) => 4,
            Net::Dat(n) => n.scale(),
        }
    }

    /// RGB in 0..1, `[1, 3, H, W]`, to `[1, 3, H*scale, W*scale]` (not clamped).
    pub fn forward(&self, x: Tensor<4>) -> Tensor<4> {
        match self {
            Net::Compact(n) => n.forward(x),
            Net::Esrgan(n) => n.forward(x),
            Net::Dat(n) => n.forward(x),
        }
    }
}
