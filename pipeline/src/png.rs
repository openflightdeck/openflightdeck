//! PNG-Bilder schreiben, so weit die Pipeline es braucht: Farbbilder mit
//! 8 Bit je Kanal ohne Transparenz, für die Höhenkacheln der
//! Geländeschummerung.
//!
//! Das Format ist einfach genug, um es hier selbst zu schreiben, statt dafür
//! eine weitere Abhängigkeit aufzunehmen: Kennung, Kopf, die gepackten
//! Bildzeilen und ein Ende, jeder Abschnitt mit Länge und Prüfsumme.

use std::io::Write;

use flate2::write::ZlibEncoder;
use flate2::{Compression, Crc};

const SIGNATURE: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];
/// Bytes je Bildpunkt: Rot, Grün, Blau.
const CHANNELS: usize = 3;

fn chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    // PNG begrenzt einen Abschnitt auf 2 GiB; die Kacheln hier sind winzig.
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    out.extend_from_slice(kind);
    out.extend_from_slice(data);
    let mut crc = Crc::new();
    crc.update(kind);
    crc.update(data);
    out.extend_from_slice(&crc.sum().to_be_bytes());
}

/// Der Paeth-Schätzer aus der PNG-Spezifikation: von links, oben und links
/// oben der Wert, der `links + oben − links oben` am nächsten liegt.
fn paeth(left: u8, up: u8, up_left: u8) -> u8 {
    let (a, b, c) = (i16::from(left), i16::from(up), i16::from(up_left));
    let estimate = a + b - c;
    let (da, db, dc) = (
        (estimate - a).abs(),
        (estimate - b).abs(),
        (estimate - c).abs(),
    );
    if da <= db && da <= dc {
        left
    } else if db <= dc {
        up
    } else {
        up_left
    }
}

/// Wendet eines der fünf Vorfilter von PNG auf eine Bildzeile an.
fn filter_row(kind: u8, row: &[u8], previous: &[u8], out: &mut Vec<u8>) {
    out.clear();
    for (index, value) in row.iter().enumerate() {
        let left = index
            .checked_sub(CHANNELS)
            .and_then(|at| row.get(at))
            .copied()
            .unwrap_or(0);
        let up = previous.get(index).copied().unwrap_or(0);
        let up_left = index
            .checked_sub(CHANNELS)
            .and_then(|at| previous.get(at))
            .copied()
            .unwrap_or(0);
        let estimate = match kind {
            1 => left,
            2 => up,
            3 => ((u16::from(left) + u16::from(up)) / 2) as u8,
            4 => paeth(left, up, up_left),
            _ => 0,
        };
        out.push(value.wrapping_sub(estimate));
    }
}

/// Schreibt ein Farbbild als PNG. `rgb` enthält zeilenweise von oben je
/// Bildpunkt Rot, Grün und Blau. `None`, wenn die Zahl der Bytes nicht zu
/// Breite und Höhe passt oder eine Seite null ist.
#[must_use]
pub fn encode_rgb(width: u32, height: u32, rgb: &[u8]) -> Option<Vec<u8>> {
    let row_bytes = (width as usize).checked_mul(CHANNELS)?;
    if width == 0 || height == 0 || rgb.len() != row_bytes.checked_mul(height as usize)? {
        return None;
    }

    // Je Zeile das Vorfilter wählen, dessen Ergebnis die kleinste Summe der
    // Beträge hat; das packt sich bei weichen Verläufen am besten.
    let mut filtered = Vec::with_capacity(rgb.len() + height as usize);
    let mut candidate = Vec::with_capacity(row_bytes);
    let mut best = Vec::with_capacity(row_bytes);
    let empty = vec![0_u8; row_bytes];
    let mut previous: &[u8] = &empty;
    for row in rgb.chunks_exact(row_bytes) {
        let mut best_kind = 0_u8;
        let mut best_cost = u64::MAX;
        for kind in 0..=4_u8 {
            filter_row(kind, row, previous, &mut candidate);
            let cost: u64 = candidate
                .iter()
                .map(|byte| u64::from((*byte as i8).unsigned_abs()))
                .sum();
            if cost < best_cost {
                best_cost = cost;
                best_kind = kind;
                std::mem::swap(&mut best, &mut candidate);
            }
        }
        filtered.push(best_kind);
        filtered.extend_from_slice(&best);
        previous = row;
    }

    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::best());
    encoder.write_all(&filtered).ok()?;
    let packed = encoder.finish().ok()?;

    let mut header = Vec::with_capacity(13);
    header.extend_from_slice(&width.to_be_bytes());
    header.extend_from_slice(&height.to_be_bytes());
    // 8 Bit je Kanal, Farbart 2 (RGB), Standardverfahren, kein Zeilensprung.
    header.extend_from_slice(&[8, 2, 0, 0, 0]);

    let mut out = Vec::with_capacity(packed.len() + 64);
    out.extend_from_slice(&SIGNATURE);
    chunk(&mut out, b"IHDR", &header);
    chunk(&mut out, b"IDAT", &packed);
    chunk(&mut out, b"IEND", &[]);
    Some(out)
}

/// Liest ein PNG zurück, das [`encode_rgb`] geschrieben hat: Breite, Höhe
/// und die Bildpunkte. Für Tests und zum Nachsehen in fertigen Kacheln;
/// andere PNG-Arten liest das nicht.
#[must_use]
pub fn decode_rgb(png: &[u8]) -> Option<(u32, u32, Vec<u8>)> {
    use std::io::Read;

    let mut rest = png.strip_prefix(&SIGNATURE)?;
    let (mut width, mut height) = (0_u32, 0_u32);
    let mut packed = Vec::new();
    loop {
        let (length, after) = rest.split_first_chunk::<4>()?;
        let length = u32::from_be_bytes(*length) as usize;
        let (kind, after) = after.split_first_chunk::<4>()?;
        let data = after.get(..length)?;
        let (crc, after) = after.get(length..)?.split_first_chunk::<4>()?;
        let mut check = Crc::new();
        check.update(kind);
        check.update(data);
        if check.sum() != u32::from_be_bytes(*crc) {
            return None;
        }
        match kind {
            b"IHDR" => {
                let (w, tail) = data.split_first_chunk::<4>()?;
                let (h, tail) = tail.split_first_chunk::<4>()?;
                if tail != [8, 2, 0, 0, 0] {
                    return None;
                }
                width = u32::from_be_bytes(*w);
                height = u32::from_be_bytes(*h);
            }
            b"IDAT" => packed.extend_from_slice(data),
            b"IEND" => break,
            _ => {}
        }
        rest = after;
    }
    let row_bytes = (width as usize).checked_mul(CHANNELS)?;
    let expected = (row_bytes + 1).checked_mul(height as usize)?;
    let mut filtered = Vec::new();
    flate2::read::ZlibDecoder::new(packed.as_slice())
        .take(expected as u64 + 1)
        .read_to_end(&mut filtered)
        .ok()?;
    if width == 0 || filtered.len() != expected {
        return None;
    }

    let mut rgb: Vec<u8> = Vec::with_capacity(row_bytes * height as usize);
    for line in filtered.chunks_exact(row_bytes + 1) {
        let (kind, line) = line.split_first()?;
        let start = rgb.len();
        for (index, value) in line.iter().enumerate() {
            // Schon gelesene Bildpunkte: links in dieser Zeile, oben und links
            // oben in der vorigen.
            let earlier = |back: usize| {
                (start + index)
                    .checked_sub(back)
                    .and_then(|position| rgb.get(position))
                    .copied()
                    .unwrap_or(0)
            };
            let has_left = index >= CHANNELS;
            let left = if has_left { earlier(CHANNELS) } else { 0 };
            let up = earlier(row_bytes);
            let up_left = if has_left {
                earlier(row_bytes + CHANNELS)
            } else {
                0
            };
            let estimate = match kind {
                0 => 0,
                1 => left,
                2 => up,
                3 => ((u16::from(left) + u16::from(up)) / 2) as u8,
                4 => paeth(left, up, up_left),
                _ => return None,
            };
            rgb.push(value.wrapping_add(estimate));
        }
    }
    Some((width, height, rgb))
}

#[cfg(test)]
mod tests {
    use super::{decode_rgb, encode_rgb};

    /// MAP-006: Ein Bild kommt Byte für Byte zurück, und die Datei hat den
    /// Aufbau, den PNG vorschreibt.
    #[test]
    fn map_006_png_round_trip() {
        let (width, height) = (37_u32, 23_u32);
        let rgb: Vec<u8> = (0..width * height * 3)
            .map(|index| ((index * 7 + index / 13 + (index % 5) * 40) % 256) as u8)
            .collect();
        let png = encode_rgb(width, height, &rgb).unwrap();
        assert_eq!(&png[..8], [0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a]);
        assert_eq!(&png[12..16], b"IHDR");
        assert_eq!(&png[png.len() - 8..png.len() - 4], b"IEND");
        assert_eq!(decode_rgb(&png), Some((width, height, rgb.clone())));

        // Ein weicher Verlauf, wie Gelände ihn hat, wird deutlich kleiner.
        let smooth: Vec<u8> = (0..256_u32 * 256)
            .flat_map(|index| {
                let (x, y) = (index % 256, index / 256);
                [128, ((x + y) / 2) as u8, ((x * 3 + y) % 256) as u8]
            })
            .collect();
        let png = encode_rgb(256, 256, &smooth).unwrap();
        assert!(png.len() < smooth.len() / 20, "{}", png.len());
        assert_eq!(decode_rgb(&png), Some((256, 256, smooth)));

        assert_eq!(encode_rgb(0, 5, &[]), None);
        assert_eq!(encode_rgb(2, 2, &[0; 11]), None);
        // Ein verändertes Byte fällt an der Prüfsumme auf.
        let mut damaged = encode_rgb(width, height, &rgb).unwrap();
        damaged[50] ^= 0x01;
        assert_eq!(decode_rgb(&damaged), None);
    }
}
