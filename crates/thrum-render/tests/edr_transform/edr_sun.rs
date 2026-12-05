//! Reviewed WP23 T2 still, sunset-clear-sun on the 1280×720 Apple Tile MetalFX route.
//! All 32 retained drawable coordinates, in capture order. The texels are the RGB
//! binary16 words of PreToneInput.colour, before the display exposure and shoulder.
//! Submission 3, world tick 0, epoch 1, timeline 0, history [4, 0], jitter phase 3.
//! See .orchestrate/evidence/APPLE-PRESENTATION/WP23/captures/matched-capture.json.

// Full native stage SHA-256: 1e3f12b88ba8a579278b4664936ba4674adc4a6f876d45e68e9321482cdefd17
pub(super) const EXPOSURE: [u32; 2] = [945_759_659, 1_167_251_525];
pub(super) const TEXELS: [(u16, u16, [u16; 3]); 32] = [
    (733, 262, [0x753f, 0x7260, 0x6d24]),
    (734, 262, [0x77d3, 0x74c2, 0x6f39]),
    (735, 262, [0x77d3, 0x74c2, 0x6f39]),
    (736, 262, [0x75d7, 0x730c, 0x6d9c]),
    (732, 263, [0x74fd, 0x71ff, 0x6ccd]),
    (733, 263, [0x77d3, 0x74c2, 0x6f28]),
    (734, 263, [0x77d3, 0x74c2, 0x6f28]),
    (735, 263, [0x77d3, 0x74c2, 0x6f28]),
    (736, 263, [0x77d3, 0x74c2, 0x6f28]),
    (737, 263, [0x7602, 0x732c, 0x6da7]),
    (732, 264, [0x7789, 0x7473, 0x6ec6]),
    (733, 264, [0x7789, 0x748c, 0x6ee6]),
    (734, 264, [0x7789, 0x748c, 0x6ee6]),
    (735, 264, [0x7789, 0x748c, 0x6ee6]),
    (736, 264, [0x7789, 0x748c, 0x6ee6]),
    (737, 264, [0x77d3, 0x748c, 0x6ee6]),
    (732, 265, [0x7789, 0x748c, 0x6eb7]),
    (733, 265, [0x7789, 0x748c, 0x6ec6]),
    (734, 265, [0x7789, 0x748c, 0x6ec6]),
    (735, 265, [0x7789, 0x748c, 0x6ec6]),
    (736, 265, [0x7789, 0x748c, 0x6ec6]),
    (737, 265, [0x7789, 0x748c, 0x6eb7]),
    (732, 266, [0x75ae, 0x72b2, 0x6d1b]),
    (733, 266, [0x7789, 0x7473, 0x6e99]),
    (734, 266, [0x7789, 0x7473, 0x6e99]),
    (735, 266, [0x7789, 0x7473, 0x6e99]),
    (736, 266, [0x7789, 0x7473, 0x6e99]),
    (737, 266, [0x7707, 0x742d, 0x6e2a]),
    (733, 267, [0x75d7, 0x72ce, 0x6d1b]),
    (734, 267, [0x7746, 0x745a, 0x6e61]),
    (735, 267, [0x7789, 0x7473, 0x6e6e]),
    (736, 267, [0x76cc, 0x7403, 0x6de1]),
];

// The reviewed capture classified these 24 samples as disk interior.
pub(super) const INTERIOR: u32 = 0x67bf_fde6;
