//! Compare incremental UTF-8 parsing with the existing whole-page DOM.
use flate2::read::GzDecoder;
use html5ever::{parse_document, tendril::TendrilSink};
use scraper::{Html, HtmlTreeSink};
use std::{io::Read, time::Instant};

/// Feed chunks including splits within multibyte characters.
fn incremental(bytes: &[u8], size: usize) -> Html {
    let mut parser =
        parse_document(HtmlTreeSink::new(Html::new_document()), Default::default()).from_utf8();
    for part in bytes.chunks(size) {
        parser.process(part.into());
    }
    parser.finish()
}

/// Check the serialized DOM before timing construction and disposal.
fn main() {
    for name in ["match_list", "seat_page_resale_open", "seat_page"] {
        let path = format!(
            "{}/src/app/clubs/larochelle/fixtures/{name}.html.gz",
            env!("CARGO_MANIFEST_DIR")
        );
        let mut page = String::new();
        GzDecoder::new(std::fs::File::open(path).unwrap())
            .read_to_string(&mut page)
            .unwrap();
        let expected = Html::parse_document(&page).html();
        for size in [0, 4096, 16384] {
            let parse = || {
                if size == 0 {
                    Html::parse_document(&page)
                } else {
                    incremental(page.as_bytes(), size)
                }
            };
            assert_eq!(parse().html(), expected);
            let mut samples = [0; 100];
            for time in &mut samples {
                let start = Instant::now();
                drop(std::hint::black_box(parse()));
                *time = start.elapsed().as_micros();
            }
            samples.sort_unstable();
            println!(
                "{name} chunk={size} p50={}us p95={}us",
                samples[49], samples[94]
            );
        }
    }
}
