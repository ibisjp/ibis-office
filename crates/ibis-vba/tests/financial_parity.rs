// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc. and Yuusuke9228 (contributed under the ibisOffice CLA, https://github.com/ibisjp/ibis-office/issues/252#issuecomment-7037009926)
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.

#[test]
fn financial_probe_exercises_intrinsics_and_error_numbers() {
    let module = ibis_vba::parse_module(include_str!("fixtures/financial_parity.bas")).unwrap();
    let mut session = module.load().unwrap();
    let standard = session.invoke("FinancialParity", &[]).unwrap();
    assert_eq!(
        standard.immediate_output,
        [
            "Double\t-69.44444444\t-55.55555556",
            "True\t100\t2",
            "25\t25\t-10\t10",
            "180\t300\t60",
            "3.2\t50",
        ],
    );
    let edges = session.invoke("FinancialEdges", &[]).unwrap();
    assert_eq!(
        edges.immediate_output,
        [
            "zero periods\t5",
            "payment timing\t0\t-142.1875",
            "depreciation period\t5",
            "negative full rate\t5",
        ],
    );
}
