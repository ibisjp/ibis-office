// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc. and Yuusuke9228 (contributed under the ibisOffice CLA, https://github.com/ibisjp/ibis-office/issues/252#issuecomment-7037009926)
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.

use ibis_vba::parse_module;

#[test]
fn portable_regexp_matches_and_replaces_with_utf16_offsets_and_captures() {
    let module = parse_module(
        r#"
Sub Main()
    Dim regex As Object, matches As Object, item As Object, alias As Object
    Set regex = CreateObject("VBScript.RegExp")
    regex.Pattern = "(ab)\1(?=!)"
    regex.IgnoreCase = True
    regex.Global = True
    Set matches = regex.Execute(ChrW(&HD83D) & ChrW(&HDE00) & "aBab! ABAB!")
    Set item = matches.Item(0)
    Set alias = matches(0)
    Debug.Print regex.Test("ABAB!"), matches.Count, item.FirstIndex, item.Length, item Is alias
    Debug.Print item.Value, item.SubMatches(0)
    Debug.Print regex.Replace("ABAB! abab!", "[$1]$$"), regex.Replace("nomatch", "X")
    For Each item In matches
        Debug.Print item.FirstIndex
    Next
    regex.Pattern = "\uD800"
    Set matches = regex.Execute("x" & ChrW(&HD800))
    Set item = matches(0)
    Debug.Print item.FirstIndex, item.Length, Hex$(AscW(item.Value) And &HFFFF&)
    regex.Pattern = "."
    Set matches = regex.Execute(ChrW(&HD83D) & ChrW(&HDE00))
    Debug.Print matches.Count, matches(1).FirstIndex
    regex.Pattern = "^v"
    regex.MultiLine = True
    Debug.Print regex.Test("first" & vbLf & "VALUE")
    On Error Resume Next
    regex.Pattern = "["
    Debug.Print regex.Test("x")
    Debug.Print Err.Number
End Sub
"#,
    )
    .unwrap();
    let result = module.load().unwrap().invoke("Main", &[]).unwrap();
    assert_eq!(
        result.immediate_output,
        [
            "True\t2\t2\t4\tTrue",
            "aBab\taB",
            "[AB]$! [ab]$!\tnomatch",
            "2",
            "8",
            "1\t1\tD800",
            "2\t1",
            "True",
            "5017",
        ]
    );
}

#[test]
fn portable_regexp_replace_uses_the_automation_parameter_names() {
    let module = parse_module(
        r#"
Sub Main()
    Dim re As Object
    Set re = CreateObject("VBScript.RegExp")
    re.Pattern = "[A-Z]+"
    Debug.Print re.Replace(replaceVar:="!", sourceString:="abcABC")
    Debug.Print re.Replace("ABCdef", replaceVar:=42)
    On Error Resume Next
    Debug.Print re.Replace(sourceString:="ABC", other:="!")
    Debug.Print Err.Number
    Err.Clear
    Debug.Print re.Replace(sourceString:="ABC")
    Debug.Print Err.Number
End Sub
"#,
    )
    .unwrap();
    let result = module.load().unwrap().invoke("Main", &[]).unwrap();
    assert_eq!(result.immediate_output, ["abc!", "42def", "448", "449"]);
}

#[test]
fn portable_regexp_uses_script_word_boundaries_and_control_escapes() {
    let module = parse_module(
        r##"
Sub Main()
    Dim re As Object
    Set re = CreateObject("VBScript.RegExp")
    re.Global = True
    re.Pattern = "\d+"
    Debug.Print re.Replace("１2٣", "#")
    re.Pattern = "[\D_]+"
    Debug.Print re.Replace("１2٣_3", "x")
    re.Pattern = "\b(\w+)\b"
    Debug.Print re.Replace("名abc_2前", "<$1>")
    re.Pattern = "\B.\B"
    Debug.Print re.Replace("xyz", "_")
    re.Pattern = "[\w-]+"
    Debug.Print re.Replace("é-a_2字", "!")
    re.Pattern = "\W+"
    Debug.Print re.Replace("é-a_2字", "!")
    re.Pattern = "\cM\cj[\b]"
    Debug.Print re.Test(vbCrLf & Chr(8))
    re.Pattern = "\\w"
    Debug.Print re.Test("\w"), re.Test("z")
End Sub
"##,
    )
    .unwrap();
    let result = module.load().unwrap().invoke("Main", &[]).unwrap();
    assert_eq!(
        result.immediate_output,
        [
            "１#٣",
            "x2x3",
            "名<abc_2>前",
            "x_z",
            "é!字",
            "!a_2!",
            "True",
            "True\tFalse"
        ]
    );
}
