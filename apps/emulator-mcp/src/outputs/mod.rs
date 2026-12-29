//! Successful structuredContent advertised by tools/list. Images stay in content.
mod packages;

use serde_json::{Map, Value, json};

fn object(required: &[(&str, Value)], optional: &[(&str, Value)]) -> Value {
    let properties: Map<_, _> = required
        .iter()
        .chain(optional)
        .map(|(key, schema)| (key.to_string(), schema.clone()))
        .collect();
    let keys: Vec<_> = required.iter().map(|(key, _)| key).collect();
    json!({"type":"object","properties":properties,"required":keys})
}

fn array(items: Value) -> Value {
    json!({"type":"array","items":items})
}

fn string() -> Value {
    json!({"type":"string"})
}
fn integer() -> Value {
    json!({"type":"integer"})
}
fn boolean() -> Value {
    json!({"type":"boolean"})
}
fn nullable(item: Value) -> Value {
    json!({"anyOf":[item,{"type":"null"}]})
}

fn dimensions(size: usize) -> Value {
    json!({"type":"array","items":integer(),"minItems":size,"maxItems":size})
}

fn preset() -> Value {
    object(
        &[
            ("preset", string()),
            ("model", string()),
            ("default_version", string()),
            ("versions", array(string())),
            ("screen", dimensions(2)),
            (
                "shape",
                json!({"type":"string", "enum":["pill", "rounded_rect", "round"]}),
            ),
            ("corner_radius", integer()),
            ("buttons", array(string())),
            ("crown", boolean()),
            ("watchface_target", string()),
            ("experimental", boolean()),
        ],
        &[("quick_app_note", string())],
    )
}

fn instance_fields() -> Vec<(&'static str, Value)> {
    vec![
        ("instance", string()),
        ("preset", string()),
        ("model", string()),
        ("version", string()),
        ("screen", dimensions(2)),
        ("watchface_target", string()),
        ("running", boolean()),
    ]
}

fn status(started: bool) -> Value {
    let mut fields = instance_fields();
    let error = object(&[("code", string()), ("message", string())], &[]);
    let boot = object(
        &[("state", json!({"enum":["starting","ready","failed"]}))],
        &[("error", error.clone())],
    );
    fields.extend([
        ("boot", nullable(boot)),
        ("boot_generation", nullable(integer())),
        (
            "bluetooth",
            nullable(
                json!({"type":"string","enum":["disconnected","connecting","connected","lost"]}),
            ),
        ),
        ("panel_visible", nullable(boolean())),
        ("qmp", nullable(string())),
        ("time_sent", nullable(string())),
    ]);
    let exit = object(
        &[
            ("code", nullable(integer())),
            ("reason", nullable(string())),
            ("at", nullable(string())),
        ],
        &[("requested", string())],
    );
    let mut optional = vec![
        ("clock_error", error.clone()),
        ("qmp_error", error.clone()),
        ("worker_error", error),
        ("exit", exit),
    ];
    if started {
        optional.push((
            "guest_preferences",
            json!(schemars::schema_for!(emulator::guest::GuestPreferences)),
        ));
    } else {
        optional.extend([
            ("diagnostics", json!({"type":"object"})),
            (
                "tools",
                nullable(json!(schemars::schema_for!(emulator::guest::GuestSettings))),
            ),
            ("tools_error", string()),
            ("tools_gdb", string()),
        ]);
    }
    object(&fields, &optional)
}

fn widget() -> Value {
    object(
        &[
            ("id", integer()),
            ("parent", nullable(integer())),
            ("kind", string()),
            ("text", nullable(string())),
            ("bounds", dimensions(4)),
            ("unclipped_bounds", nullable(dimensions(4))),
            (
                "properties",
                array(json!(schemars::schema_for!(emulator::WidgetProperty))),
            ),
            ("visible", nullable(boolean())),
        ],
        &[],
    )
}

fn device(name: &str) -> Option<Value> {
    let mut fields = vec![("instance", string())];
    match name {
        "emulator_list_presets" => return Some(object(&[("presets", array(preset()))], &[])),
        "emulator_list_instances" => {
            let issue = object(&[("instance", string()), ("message", string())], &[]);
            return Some(object(
                &[
                    ("instances", array(object(&instance_fields(), &[]))),
                    ("issues", array(issue)),
                ],
                &[],
            ));
        }
        "emulator_create_instance" => return Some(object(&instance_fields(), &[])),
        "emulator_delete_instance" => fields.push(("deleted", boolean())),
        "device_start" | "device_restart" => return Some(status(true)),
        "device_status" => return Some(status(false)),
        "device_faults" => {
            return Some(json!(schemars::schema_for!(emulator::faults::FaultReport)));
        }
        "device_stop" => fields.extend([("stopped", boolean()), ("reason", string())]),
        "device_logs" => {
            let entry = object(
                &[
                    ("time", string()),
                    ("task", json!({"type":"integer"})),
                    ("level", nullable(string())),
                    ("core", string()),
                    ("tag", nullable(string())),
                    ("message", string()),
                ],
                &[],
            );
            let mut schema = object(
                &fields,
                &[
                    ("firmware", string()),
                    ("emulator", string()),
                    ("bluetooth", string()),
                    ("source", json!(schemars::schema_for!(emulator::LogSource))),
                    ("path", string()),
                    ("entries", array(entry)),
                    (
                        "cursor",
                        json!(schemars::schema_for!(emulator::guest::GuestLogCursor)),
                    ),
                    ("gap", boolean()),
                    ("truncated", boolean()),
                ],
            );
            schema["oneOf"] = json!([
                {"required":["firmware","emulator","bluetooth"]},
                {"required":["source","path","entries"]}
            ]);
            return Some(schema);
        }
        "device_screenshot" => fields.extend([
            ("path", string()),
            ("screen", dimensions(2)),
            ("captured", string()),
            ("raw", boolean()),
        ]),
        "device_widget_tree" => fields.extend([
            ("screen", dimensions(2)),
            (
                "layer",
                json!({"type":"string","enum":["active","top","system"]}),
            ),
            ("revision", string()),
            ("total", integer()),
            ("offset", integer()),
            ("next_offset", nullable(integer())),
            ("nodes", array(widget())),
        ]),
        "device_input" => {
            let step = object(
                &[(
                    "type",
                    json!({"type":"string","enum":["wake","tap","swipe","button","crown"]}),
                )],
                &[("panel_visible", boolean())],
            );
            fields.extend([("sent", integer()), ("results", array(step))]);
        }
        "device_set_time" => fields.push(("time_sent", string())),
        "guest_configure" => fields.push((
            "tools",
            nullable(json!(schemars::schema_for!(emulator::guest::GuestSettings))),
        )),
        "guest_diagnostics" => {
            return Some(json!(schemars::schema_for!(crate::guest::DiagnosticsReply)));
        }
        "guest_files" => return Some(json!(schemars::schema_for!(crate::guest::FilesReply))),
        "guest_transfer" => fields.extend([
            ("path", string()),
            ("local", string()),
            ("bytes", integer()),
        ]),
        "guest_edit" => fields.extend([
            ("path", string()),
            ("to", nullable(string())),
            ("applied", boolean()),
        ]),
        "guest_shell" => fields.push(("output", string())),
        "device_sensors" => {
            return Some(json!(schemars::schema_for!(crate::device::SensorReply)));
        }
        "device_set_sensor" => fields.push(("accepted", boolean())),
        _ => return None,
    }
    Some(object(&fields, &[]))
}

pub(super) fn schema(name: &str) -> Map<String, Value> {
    let Some(Value::Object(schema)) = device(name).or_else(|| packages::schema(name)) else {
        panic!("工具 {name} 缺少输出结构")
    };
    schema
}
