// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc. and Yuusuke9228 (contributed under the ibisOffice CLA, https://github.com/ibisjp/ibis-office/issues/252#issuecomment-7037009926)
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.

struct EnglishLocale;

impl ibis_vba::Host for EnglishLocale {
    fn comparison_locale(&self) -> Option<&str> {
        Some("en-US")
    }
}

#[test]
fn fixed_point_probe_covers_subtypes_rounding_overflow_and_negative_dates() {
    let module =
        ibis_vba::parse_module(include_str!("fixtures/fixed_point_boundaries_parity.bas")).unwrap();
    let result = module
        .load()
        .unwrap()
        .invoke_with_host("FixedPointBoundaryProbe", &[], &mut EnglishLocale)
        .unwrap();
    assert_eq!(
        result.immediate_output,
        [
            "sum|Decimal|3.25",
            "product|Decimal|2.5",
            "decimal divide|Decimal|1.6",
            "currency divide|Decimal|0.625",
            "currency double|Currency|3.25",
            "round currency even|Integer|2",
            "round decimal even|Long|2",
            "round decimal odd|Long|-4",
            "decimal integer division|Long|2",
            "decimal modulus|Long|1",
            "negative date addition|Double|-1.5",
            "negative date difference|Double|-0.5",
            "date chronology|Integer|0",
            "date fractions|Integer|0",
            "date add crossing epoch|Double|0",
            "decimal long boundary (error)|Long|6",
            "above exact half|Long|0",
            "long overflow error|Long|6",
            "rounded zero divisor|Long|11",
        ]
    );
}

#[test]
fn fixed_point_conversion_probe_distinguishes_parse_rounding_and_overflow() {
    let module = ibis_vba::parse_module(include_str!(
        "fixtures/fixed_point_native_conversion_probe.bas"
    ))
    .unwrap();
    let result = module
        .load()
        .unwrap()
        .invoke_with_host("CaptureFixedPointConversions", &[], &mut EnglishLocale)
        .unwrap();
    assert_eq!(
        result.immediate_output,
        [
            "2147483647.499999999999|Decimal|CLng|0|6",
            "0.5000000000000000000000000001|Decimal|OK|0|0",
            "2147483647.500000000001|Decimal|CLng|0|6",
            "2147483647.5|Decimal|CLng|0|6",
            "-2147483648.5|Decimal|OK|-2147483648|0",
            "-2147483648.500000000001|Decimal|OK|-2147483648|0",
            "-0.5000000000000000000000000001|Decimal|OK|0|0",
            "0.4999999999999999999999999999|Decimal|OK|0|0",
            "0.5|Decimal|OK|0|0",
            "1.5|Decimal|OK|2|0",
            "2.5|Decimal|OK|2|0",
            "2147483647.4999|Decimal|OK|2147483647|0",
            "2147483647|Decimal|OK|2147483647|0",
            "2147483647.0001|Decimal|OK|2147483647|0",
            "-2147483648|Decimal|OK|-2147483648|0",
            "-2147483648.0001|Decimal|OK|-2147483648|0",
            "2147483646.5|Decimal|OK|2147483646|0",
            "-2147483647.5|Decimal|OK|-2147483648|0",
        ]
    );
}
