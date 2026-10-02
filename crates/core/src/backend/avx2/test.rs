use super::*;
use crate::backend::SearchHit;
use crate::candidate::CandidateConfig;

const CONFIG: CandidateConfig = CandidateConfig {
    commit: 0xeb366895,
    node_suffix: 0xebac62b9,
};

#[test]
fn rustcrypto_avx2_search_handles_scalar_tail() {
    if !is_available() {
        return;
    }

    let progress: ProgressReporter = std::sync::Arc::new(|_| {});
    let config = SearchConfig {
        candidate: CONFIG,
        start_index: 0,
        max_index: 3,
        leading_zero_bits: 0,
    };
    let outcome = search(&config, &progress).expect("AVX2 must be available");
    assert_eq!(outcome.hit, Some(SearchHit { index: 0 }));
    assert_eq!(outcome.processed, 1);
    assert_eq!(outcome.backend_name, "avx2-4x");
}

#[test]
fn avx2_first_words_match_rustcrypto() {
    if !is_available() {
        return;
    }

    let bases = [
        0,
        1,
        0xffff,
        1 << 16,
        1 << 28,
        1 << 30,
        1 << 42,
        (1 << 58) - 4,
    ];
    for base in bases {
        for offset in 0..128u64 {
            let indices = [
                base + offset,
                base + offset + 1,
                base + offset + 2,
                base + offset + 3,
            ];
            if indices[3] >= (1 << 58) {
                continue;
            }

            let actual = first_digest_words(indices, CONFIG);
            for (lane, &index) in indices.iter().enumerate() {
                let expected = candidate::digest_word(&candidate::digest(index, CONFIG));
                assert_eq!(actual[lane], expected, "index {index}");
            }
        }
    }
}

#[test]
fn avx2_independent_lanes_match_rustcrypto() {
    if !is_available() {
        return;
    }

    let indices = [0, (1 << 30) - 1, 1 << 42, candidate::MAX_UUID_INDEX - 1];
    for config in [
        CONFIG,
        CandidateConfig {
            commit: 0,
            node_suffix: 0,
        },
        CandidateConfig {
            commit: u32::MAX,
            node_suffix: u32::MAX,
        },
    ] {
        let actual = first_digest_words(indices, config);
        for (lane, &index) in indices.iter().enumerate() {
            let expected = candidate::digest_word(&candidate::digest(index, config));
            assert_eq!(actual[lane], expected, "index {index}, config {config:?}");
        }
    }
}

#[test]
fn avx2_search_preserves_minimum_and_progress_across_boundaries() {
    if !is_available() {
        return;
    }

    let ranges = [
        (0, 3),
        (1, 8),
        (253, 521),
        ((1 << 16) - 3, 521),
        ((1 << 28) - 3, 521),
        ((1 << 30) - 3, 521),
        ((1 << 42) - 3, 521),
        (candidate::MAX_UUID_INDEX - 521, 521),
        (SEARCH_CHUNK_SIZE - 3, SEARCH_CHUNK_SIZE + 7),
    ];
    for (start, count) in ranges {
        for leading_zero_bits in [0, 8, 64] {
            let config = SearchConfig {
                candidate: CONFIG,
                start_index: start,
                max_index: start + count,
                leading_zero_bits,
            };
            let expected = (start..config.max_index).find(|&index| {
                candidate::matches_leading_zero_bits(
                    candidate::digest_word(&candidate::digest(index, CONFIG)),
                    leading_zero_bits,
                )
            });
            let reported = std::sync::Arc::new(std::sync::atomic::AtomicU64::new(0));
            let progress: ProgressReporter = {
                let reported = std::sync::Arc::clone(&reported);
                std::sync::Arc::new(move |count| {
                    reported.fetch_add(count, std::sync::atomic::Ordering::Relaxed);
                })
            };
            let outcome = search(&config, &progress).expect("AVX2 must be available");
            assert_eq!(outcome.hit, expected.map(|index| SearchHit { index }));
            assert_eq!(
                outcome.processed,
                expected.map_or(config.max_index, |index| index + 1)
            );
            assert_eq!(
                reported.load(std::sync::atomic::Ordering::Relaxed),
                outcome.processed - start
            );
            if expected.is_none() {
                assert_eq!(outcome.evaluated, count);
            }
        }
    }
}
