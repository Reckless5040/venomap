//! Shapes traced from SVG drawings of the devices, for the canvas drawings.

use iced::widget::canvas::Path;
use iced::Point;

/// Builds a path from SVG path data that uses only absolute M, L, Q, C and
/// Z, passing every point through `map` (from the trace's units into
/// wherever the path is drawn).
pub fn path(data: &str, map: impl Fn(f32, f32) -> Point) -> Path {
    let mut numbers = Vec::new();
    let mut commands = Vec::new();
    let mut token = String::new();
    let flush = |token: &mut String, numbers: &mut Vec<f32>| {
        if !token.is_empty() {
            numbers.push(token.parse().unwrap_or(0.0));
            token.clear();
        }
    };
    for ch in data.chars() {
        match ch {
            'M' | 'L' | 'Q' | 'C' | 'Z' => {
                flush(&mut token, &mut numbers);
                commands.push((ch, numbers.len()));
            }
            '0'..='9' | '.' | '-' => {
                if ch == '-' {
                    flush(&mut token, &mut numbers);
                }
                token.push(ch);
            }
            _ => flush(&mut token, &mut numbers),
        }
    }
    flush(&mut token, &mut numbers);

    Path::new(|builder| {
        for (index, (command, start)) in commands.iter().enumerate() {
            let end = commands
                .get(index + 1)
                .map_or(numbers.len(), |(_, next)| *next);
            let args = &numbers[*start..end];
            let point = |i: usize| map(args[i], args[i + 1]);
            match command {
                'M' if args.len() >= 2 => {
                    builder.move_to(point(0));
                    for i in (2..args.len().saturating_sub(1)).step_by(2) {
                        builder.line_to(point(i));
                    }
                }
                'L' => {
                    for i in (0..args.len().saturating_sub(1)).step_by(2) {
                        builder.line_to(point(i));
                    }
                }
                'Q' => {
                    for i in (0..args.len().saturating_sub(3)).step_by(4) {
                        builder.quadratic_curve_to(point(i), point(i + 2));
                    }
                }
                'C' => {
                    for i in (0..args.len().saturating_sub(5)).step_by(6) {
                        builder.bezier_curve_to(point(i), point(i + 2), point(i + 4));
                    }
                }
                'Z' => builder.close(),
                _ => {}
            }
        }
    })
}

/// The points of SVG path data, in order, without the commands: for
/// checking a trace in tests.
#[cfg(test)]
pub fn points(data: &str) -> Vec<(f32, f32)> {
    let numbers: Vec<f32> = data
        .replace(['M', 'L', 'Q', 'C', 'Z', ','], " ")
        .replace('-', " -")
        .split_whitespace()
        .filter_map(|n| n.parse().ok())
        .collect();
    numbers.chunks_exact(2).map(|p| (p[0], p[1])).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_point_goes_through_the_map() {
        let data = "M1,2 L3,4 Q5,6 7,8 C9,10 11,12 13,14 Z";
        let seen = std::cell::RefCell::new(Vec::new());
        let _ = path(data, |x, y| {
            seen.borrow_mut().push((x, y));
            Point::new(x, y)
        });
        assert_eq!(*seen.borrow(), points(data));
        assert_eq!(seen.borrow().len(), 7);
    }

    #[test]
    fn negative_numbers_need_no_separator() {
        assert_eq!(points("M1-2 L-3,4"), vec![(1.0, -2.0), (-3.0, 4.0)]);
    }
}
