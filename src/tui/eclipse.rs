use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};

pub const ECLIPSE_WIDTH: usize = 63;
pub const ECLIPSE_HEIGHT: usize = 25;
const DURATION_SECS: f64 = 14.0;

#[derive(Debug, Clone, Copy)]
pub struct EclipsePalette {
    pub sun_core: Color,
    pub sun_rim: Color,
    pub corona_inner: Color,
    pub corona_rays: Color,
    pub stars: Color,
}

impl EclipsePalette {
    pub fn solar() -> Self {
        Self {
            sun_core: Color::Rgb(255, 212, 154),
            sun_rim: Color::Rgb(255, 232, 190),
            corona_inner: Color::Rgb(255, 184, 108),
            corona_rays: Color::Rgb(215, 150, 88),
            stars: Color::Rgb(110, 118, 142),
        }
    }

    pub fn code_swarm() -> Self {
        Self {
            sun_core: Color::Rgb(150, 212, 255),
            sun_rim: Color::Rgb(205, 234, 255),
            corona_inner: Color::Rgb(105, 178, 255),
            corona_rays: Color::Rgb(84, 136, 214),
            stars: Color::Rgb(100, 114, 148),
        }
    }

    pub fn security_swarm() -> Self {
        Self {
            sun_core: Color::Rgb(255, 158, 194),
            sun_rim: Color::Rgb(255, 206, 224),
            corona_inner: Color::Rgb(255, 118, 168),
            corona_rays: Color::Rgb(198, 92, 140),
            stars: Color::Rgb(126, 108, 138),
        }
    }
}

pub struct EclipseFrame {
    pub lines: Vec<Line<'static>>,
    pub phase: &'static str,
    pub progress_bar: String,
}

pub fn render_frame(elapsed_secs: f64, max_height: usize, palette: EclipsePalette) -> EclipseFrame {
    let t = (elapsed_secs % DURATION_SECS) / DURATION_SECS;
    // Moon position in solar radii. Pause at full sun and totality.
    let moon_offset = if t < 0.5 {
        -2.35 * ((0.43 - t) / 0.33).clamp(0.0, 1.0)
    } else {
        2.35 * ((t - 0.57) / 0.33).clamp(0.0, 1.0)
    };

    let height = max_height.min(ECLIPSE_HEIGHT);
    let mut lines = Vec::with_capacity(height);
    let half_w = (ECLIPSE_WIDTH - 1) as f64 / 2.0;
    let half_h = (height as f64 - 1.0) / 2.0;
    // Leave room for the corona and compensate for the 1:2 terminal cell aspect ratio.
    let radius = (half_h - (half_h * 0.28).round()).max(1.0);
    let moon_x = moon_offset * radius;

    for j in 0..height {
        let mut spans: Vec<Span<'static>> = Vec::new();
        let mut current_style = Style::default();
        let mut current_run = String::with_capacity(ECLIPSE_WIDTH);

        for i in 0..ECLIPSE_WIDTH {
            let x = (i as f64 - half_w) * 0.5;
            let y = j as f64 - half_h;
            let (ch, color) = eclipse_cell(x, y, radius, moon_x, palette);

            let style = if ch == ' ' {
                Style::default()
            } else if ch == '@' || ch == '*' {
                Style::default().fg(color).add_modifier(Modifier::BOLD)
            } else {
                Style::default().fg(color)
            };

            if style != current_style && !current_run.is_empty() {
                spans.push(Span::styled(
                    std::mem::take(&mut current_run),
                    current_style,
                ));
            }
            current_style = style;
            current_run.push(ch);
        }

        if !current_run.is_empty() {
            spans.push(Span::styled(current_run, current_style));
        }
        lines.push(Line::from(spans));
    }

    let phase = if moon_offset.abs() < 0.03 {
        "TOTALITY"
    } else if moon_offset.abs() >= 2.0 {
        "FULL SUN"
    } else if moon_offset < 0.0 {
        "INGRESS"
    } else {
        "EGRESS"
    };

    let n = (t * 24.0).round() as usize;
    let filled = n.min(24);
    let progress_bar = format!(
        "[{}{}]",
        "=".repeat(filled),
        "-".repeat(24usize.saturating_sub(filled))
    );

    EclipseFrame {
        lines,
        phase,
        progress_bar,
    }
}

fn eclipse_cell(
    x: f64,
    y: f64,
    radius: f64,
    moon_x: f64,
    palette: EclipsePalette,
) -> (char, Color) {
    let edge = x.hypot(y) - radius;
    let shadow = (x - moon_x).hypot(y) < radius - 0.35;
    if shadow && edge < 0.4 {
        return (' ', palette.stars);
    }

    if edge < -0.35 {
        // Contours of varying density give the exposed crescent a luminous core.
        let depth = -edge / radius;
        let grain = (1.6 * x + y).sin() * (2.3 * y - x).cos();
        return match depth + 0.18 * grain {
            v if v > 0.55 => ('@', palette.sun_rim),
            v if v > 0.26 => ('#', palette.sun_core),
            v if v > 0.12 => ('%', palette.sun_core),
            _ => ('+', palette.corona_inner),
        };
    }
    if edge < 0.4 {
        return ('*', palette.sun_rim);
    }

    let dx = x.abs();
    let dy = y.abs();
    if dy < 0.5 && edge < 6.5 {
        let beam = if edge < 1.5 {
            '='
        } else if edge < 5.0 {
            '-'
        } else {
            '.'
        };
        return (beam, palette.corona_inner);
    }
    if dx < 0.25 && dy <= radius * 1.4 {
        return ('|', palette.corona_inner);
    }

    // Taper the streamers between the four main diffraction spikes.
    let angle = dy.atan2(dx);
    let ray = (angle * 6.0).cos().abs().powi(24);
    if edge < 0.9 + radius * (0.05 + 0.28 * ray) {
        let glyph = if edge < 0.85 {
            '+'
        } else if ray < 0.65 || dx < 1.0 {
            '.'
        } else if x * y > 0.0 {
            '\\'
        } else {
            '/'
        };
        return (glyph, palette.corona_rays);
    }

    let col = (x * 2.0) as i32;
    let row = (y * 2.0) as i32;
    let star = match col * 31 + row * 47 + col * row * 7 {
        n if n.rem_euclid(137) == 0 => '+',
        n if n.rem_euclid(73) == 0 => '.',
        _ => ' ',
    };
    (star, palette.stars)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_expected_eclipse_phases_across_cycle() {
        let full = render_frame(0.5, 25, EclipsePalette::solar());
        assert_eq!(full.phase, "FULL SUN");
        assert_eq!(full.lines.len(), 25);

        let ingress = render_frame(3.5, 25, EclipsePalette::solar());
        assert_eq!(ingress.phase, "INGRESS");

        let totality = render_frame(7.0, 25, EclipsePalette::solar());
        assert_eq!(totality.phase, "TOTALITY");

        let egress = render_frame(10.5, 25, EclipsePalette::solar());
        assert_eq!(egress.phase, "EGRESS");
    }

    #[test]
    fn fits_the_entire_ring_in_short_terminals() {
        for height in 7..=ECLIPSE_HEIGHT {
            let frame = render_frame(7.0, height, EclipsePalette::code_swarm());
            assert_eq!(frame.lines.len(), height);
            assert!(frame.lines.iter().all(|line| line.width() == ECLIPSE_WIDTH));
            let center = ECLIPSE_WIDTH / 2;
            let column: String = frame
                .lines
                .iter()
                .map(|line| line.to_string().chars().nth(center).unwrap())
                .collect();
            assert_eq!(column.matches('*').count(), 2, "{column}");
            assert_eq!(column.as_bytes()[height / 2], b' ');
        }
    }
}
