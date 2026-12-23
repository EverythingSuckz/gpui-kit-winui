//! How wide a TableView's columns are (`TableView_Layout.cpp`).

/// `TableViewColumn.Width`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TableViewColumnWidth {
    Px(f32),
    /// As wide as the header and the cells on screen need.
    Auto,
    /// A share of what the other columns leave.
    Star(f32),
}

impl From<gpui_kit::Pixels> for TableViewColumnWidth {
    fn from(width: gpui_kit::Pixels) -> Self {
        Self::Px(width.as_f32())
    }
}

/// `TableViewColumn.Width` and `MinWidth` when unset.
pub(super) const DEFAULT_WIDTH: f32 = 120.;
pub(super) const DEFAULT_MIN: f32 = 20.;

#[derive(Clone, Copy, Debug)]
pub(super) struct Track {
    pub width: TableViewColumnWidth,
    pub min: f32,
    pub max: f32,
    /// What an `Auto` column's content needs.
    pub content: f32,
    pub resizable: bool,
}

impl Track {
    fn clamp(&self, width: f32) -> f32 {
        width.min(self.max).max(self.min)
    }

    /// Its width where nothing limits the table; stars take the default.
    fn natural(&self) -> f32 {
        self.clamp(match self.width {
            TableViewColumnWidth::Px(width) => width,
            TableViewColumnWidth::Auto => self.content,
            TableViewColumnWidth::Star(_) => DEFAULT_WIDTH,
        })
    }

    fn star(&self) -> Option<f32> {
        match self.width {
            TableViewColumnWidth::Star(weight) => Some(weight.max(0.)),
            _ => None,
        }
    }
}

pub(super) fn natural_width(tracks: &[Track]) -> f32 {
    tracks.iter().map(Track::natural).sum()
}

/// Every column's left edge and the end of the last, on whole device pixels.
pub(super) fn edges(tracks: &[Track], viewport: f32, scale: f32) -> Vec<f32> {
    let mut edges = vec![0.];
    let mut at = 0.;
    for width in widths(tracks, viewport) {
        at += width;
        edges.push((at * scale).round() / scale);
    }
    edges
}

fn widths(tracks: &[Track], viewport: f32) -> Vec<f32> {
    let mut widths: Vec<f32> = tracks.iter().map(Track::natural).collect();
    let mut open: Vec<usize> = (0..tracks.len()).filter(|&i| tracks[i].star().is_some()).collect();
    let fixed: f32 = (0..tracks.len()).filter(|i| !open.contains(i)).map(|i| widths[i]).sum();
    let mut left = viewport - fixed;
    // shares that break a limit are held at it, and the rest is shared out again
    while !open.is_empty() {
        let weight: f32 = open.iter().filter_map(|&i| tracks[i].star()).sum();
        let share = |i: usize| if weight > 0. { left.max(0.) * tracks[i].star().unwrap_or(0.) / weight } else { 0. };
        let over: f32 = open.iter().map(|&i| tracks[i].clamp(share(i)) - share(i)).sum();
        for &i in &open {
            widths[i] = tracks[i].clamp(share(i));
        }
        let held: Vec<usize> = open
            .iter()
            .copied()
            .filter(|&i| {
                let by = widths[i] - share(i);
                over == 0. || (over > 0. && by > 0.) || (over < 0. && by < 0.)
            })
            .collect();
        left -= held.iter().map(|&i| widths[i]).sum::<f32>();
        open.retain(|i| !held.contains(i));
    }
    widths
}

/// How narrow and how wide a drag may make `column`: next to stars it can only
/// take what they can give, so the table still fits.
pub(super) fn resize_bounds(tracks: &[Track], column: usize, widths: &[f32], viewport: f32) -> (f32, f32) {
    let track = &tracks[column];
    let gives = |i: usize| i > column && tracks[i].star().is_some() && tracks[i].resizable;
    if !tracks.iter().any(|t| t.star().is_some()) {
        return (track.min, track.max);
    }
    if is_pinned(tracks, column) {
        return (widths[column], widths[column]);
    }
    let reserved: f32 = (0..tracks.len()).filter(|&i| i != column).map(|i| if gives(i) { tracks[i].min } else { widths[i] }).sum();
    (track.min, track.max.min((viewport - reserved).max(widths[column])).max(track.min))
}

/// A column no drag can change: fixed, or a star with no star after it to trade with.
pub(super) fn is_pinned(tracks: &[Track], column: usize) -> bool {
    let track = &tracks[column];
    track.min >= track.max
        || (track.star().is_some() && !tracks[column + 1..].iter().any(|t| t.star().is_some() && t.resizable))
}

#[cfg(test)]
mod tests {
    use super::*;
    use TableViewColumnWidth::*;

    fn track(width: TableViewColumnWidth, min: f32, max: f32) -> Track {
        Track { width, min, max, content: 77., resizable: true }
    }

    #[test]
    fn stars_share_what_is_left() {
        let tracks = [track(Star(1.), 20., f32::INFINITY), track(Px(140.), 20., f32::INFINITY), track(Star(2.), 20., f32::INFINITY)];
        assert_eq!(widths(&tracks, 440.), [100., 140., 200.]);
        assert_eq!(natural_width(&tracks), 380.);
    }

    #[test]
    fn a_star_at_its_limit_leaves_the_rest_to_the_others() {
        let tracks = [track(Star(1.), 200., f32::INFINITY), track(Star(1.), 20., f32::INFINITY), track(Star(1.), 20., 60.)];
        assert_eq!(widths(&tracks, 360.), [200., 100., 60.]);
        // with no room the table overflows rather than break a minimum
        assert_eq!(widths(&tracks, 100.), [200., 20., 20.]);
    }

    #[test]
    fn edges_land_on_device_pixels() {
        let tracks = [track(Px(33.3), 20., 900.), track(Auto, 20., 900.), track(Px(10.), 20., 900.)];
        assert_eq!(edges(&tracks, 0., 1.25), [0., 33.6, 110.4, 130.4]);
    }

    #[test]
    fn a_drag_takes_no_more_than_the_stars_after_it_can_give() {
        let tracks = [track(Px(100.), 20., f32::INFINITY), track(Star(1.), 50., f32::INFINITY)];
        assert_eq!(resize_bounds(&tracks, 0, &[100., 200.], 300.), (20., 250.));
        assert_eq!(resize_bounds(&tracks, 1, &[100., 200.], 300.), (200., 200.));
        assert_eq!(resize_bounds(&tracks[..1], 0, &[100.], 300.), (20., f32::INFINITY));
    }
}
