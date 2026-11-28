use crate::Error;

#[derive(Clone, Copy)]
pub(super) struct Part {
    pub(super) origin: [u32; 2],
    pub(super) atlas: [u32; 2],
    pub(super) extent: [u32; 2],
}

pub(super) struct Atlas {
    pub(super) parts: Vec<Part>,
    pub(super) extent: [u32; 2],
}

impl Atlas {
    pub(super) fn new(size: u32, [across, down]: [u32; 2]) -> Result<Self, Error> {
        if across == 0 || down == 0 || across > size || down > size {
            return Err(Error::Unsupported("weather volume part grid"));
        }
        let boundary = |i, n| {
            u32::try_from(u64::from(i) * u64::from(size) / u64::from(n))
                .expect("within the admitted level size")
        };
        let extent = [
            across.checked_mul(2).and_then(|pad| size.checked_add(pad)),
            down.checked_mul(2).and_then(|pad| size.checked_add(pad)),
        ];
        let [Some(width), Some(height)] = extent else {
            return Err(Error::Unsupported("weather volume apron extent"));
        };
        let mut parts = Vec::new();
        for y in 0..down {
            for x in 0..across {
                let origin = [boundary(x, across), boundary(y, down)];
                parts.push(Part {
                    origin,
                    atlas: [origin[0] + 2 * x, origin[1] + 2 * y],
                    extent: [
                        boundary(x + 1, across) - origin[0] + 2,
                        boundary(y + 1, down) - origin[1] + 2,
                    ],
                });
            }
        }
        Ok(Self {
            parts,
            extent: [width, height],
        })
    }
}
