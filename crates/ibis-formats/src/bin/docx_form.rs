// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc. and masanork (contributed under the ibisOffice CLA, https://github.com/ibisjp/ibis-office/issues/270)
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
use ibis_formats::{form_data, form_template};
use std::{error::Error, fs, io::Write, path::Path};

fn read_structured(path: &std::ffi::OsStr) -> Result<serde_json::Value, Box<dyn Error>> {
    Ok(form_data::parse_structured(&fs::read_to_string(path)?)?)
}

fn write_new(path: &Path, bytes: &[u8]) -> Result<(), Box<dyn Error>> {
    fs::OpenOptions::new().write(true).create_new(true).open(path)?.write_all(bytes)?;
    Ok(())
}

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    match args.as_slice() {
        [command, template] if command == "inspect" => {
            let fields = form_template::inspect(&fs::read(template)?)?;
            println!("{}", serde_json::to_string_pretty(&fields)?);
        }
        // FORM and RECORD are JSON or YAML.
        [command, template, definition, record, output] if command == "fill" => {
            let result = form_template::fill(
                &fs::read(template)?,
                &read_structured(definition)?,
                &read_structured(record)?,
            )?;
            write_new(Path::new(output), &result)?;
        }
        // One DOCX per CSV row, named record-1.docx, record-2.docx ... in OUTDIR.
        [command, template, definition, csv, out_dir] if command == "fill-csv" => {
            let results = form_template::fill_csv(&fs::read(template)?, &fs::read_to_string(definition)?, &fs::read_to_string(csv)?)?;
            for (n, bytes) in results.iter().enumerate() {
                write_new(&Path::new(out_dir).join(format!("record-{}.docx", n + 1)), bytes)?;
            }
        }
        // The DOCX template as Markdown (`{{form:ID}}` for each field) and back (#270).
        [command, input, output] if command == "export-md" => {
            let markdown = ibis_formats::markdown::export_docx_to_markdown(&fs::read(input)?)?;
            write_new(Path::new(output), markdown.as_bytes())?;
        }
        [command, input, output] if command == "compile-md" => {
            write_new(Path::new(output), &ibis_formats::markdown::import_markdown_to_docx_bytes(&fs::read(input)?)?)?;
        }
        [command, template] if command == "inspect-md" => {
            println!("{}", serde_json::to_string_pretty(&form_template::inspect_markdown(&fs::read(template)?)?)?);
        }
        // A Markdown template is filled directly (the definition's markdownTemplateSha256).
        [command, template, definition, record, output] if command == "fill-md" => {
            let result = form_template::fill_markdown(&fs::read(template)?, &read_structured(definition)?, &read_structured(record)?)?;
            write_new(Path::new(output), &result)?;
        }
        // A definition (JSON) for the template's tagged fields, every one `text`; edit the types by hand.
        [command, template, form_id] if command == "make-definition" => {
            let definition = form_template::make_definition(&fs::read(template)?, &form_id.to_string_lossy())?;
            println!("{}", serde_json::to_string_pretty(&definition)?);
        }
        // The header row of the CSV for this form (a blank sheet to fill in).
        [command, definition] if command == "csv-header" => {
            print!("{}", form_data::records_to_csv(&read_structured(definition)?, &[])?);
        }
        _ => return Err("usage: docx_form inspect TEMPLATE | fill TEMPLATE FORM RECORD OUTPUT.docx | fill-csv TEMPLATE FORM RECORDS.csv OUTDIR | make-definition TEMPLATE FORM_ID | export-md TEMPLATE.docx OUT.md | compile-md IN.md OUT.docx | inspect-md TEMPLATE.md | fill-md TEMPLATE.md FORM RECORD OUTPUT.docx | csv-header FORM (FORM and RECORD are JSON or YAML)".into()),
    }
    Ok(())
}
