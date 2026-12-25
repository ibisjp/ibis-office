// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc. and Yuusuke9228 (contributed under the ibisOffice CLA, https://github.com/ibisjp/ibis-office/issues/252#issuecomment-7037009926)
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.

use ibis_vba::{Host, HostError, Value, parse_module};

struct Environment;

impl Host for Environment {
    fn global(&mut self, name: &str, arguments: &[Value]) -> Result<Option<Value>, HostError> {
        if name != "environ" {
            return Ok(None);
        }
        let text = match arguments {
            [Value::Long(1)] => "FIRST=one",
            [Value::Long(2)] => "SECOND=二",
            [Value::Text(name)] if name.eq_ignore_ascii_case("second") => "二",
            [Value::Text(_) | Value::Long(_)] => "",
            _ => panic!("Environ selector did not reach the host with its declared type"),
        };
        Ok(Some(Value::Text(text.into())))
    }
}

#[test]
fn environ_binds_named_and_positional_selectors_before_reading_the_host() {
    let module = parse_module(
        r#"
Sub Probe()
    Debug.Print Environ(Number:=2.5), VBA.Interaction.Environ$(EnvString:="sECOND")
    Debug.Print Environ(1), Environ("1"), Environ(1000), Environ$("absent")
    Debug.Print VarType(Environ("second")), VarType(Environ$("second"))
    On Error Resume Next
    Debug.Print Environ(Number:=2, EnvString:="second")
    Debug.Print Err.Number
    Err.Clear
    Debug.Print Environ(Null)
    Debug.Print Err.Number
End Sub
"#,
    )
    .unwrap();
    let result = module
        .load()
        .unwrap()
        .invoke_with_host("Probe", &[], &mut Environment)
        .unwrap();
    assert_eq!(
        result.immediate_output,
        ["SECOND=二\t二", "FIRST=one\t\t\t", "8\t8", "450", "94"]
    );
}
