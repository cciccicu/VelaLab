//! Successful structuredContent advertised by tools/list. Images stay in content.
mod packages;

use schemars::{JsonSchema, generate::SchemaSettings};
use serde_json::{Map, Value, json};

// These schemas are placed below the tool's root. Local $defs would leave
// dangling references, so embed their (nonrecursive) field types inline.
fn typed<T: JsonSchema>() -> Value {
    let mut generator = SchemaSettings::draft2020_12()
        .for_serialize()
        .with(|settings| settings.inline_subschemas = true)
        .into_generator();
    json!(generator.subschema_for::<T>())
}

fn variants(common: &[(&str, Value)], choices: impl IntoIterator<Item = Value>) -> Value {
    let mut schema = object(common, &[]);
    schema["oneOf"] = Value::Array(choices.into_iter().collect());
    schema
}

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

fn model() -> Value {
    let canopus = typed::<emulator::canopus_manager::Support>();
    object(
        &[
            ("model_name", string()),
            ("model", string()),
            ("default_version", string()),
            ("canopus", canopus.clone()),
            ("variant_count", integer()),
            ("screen", dimensions(2)),
            (
                "shape",
                json!({"type":"string", "enum":["pill", "rounded_rect", "round"]}),
            ),
            ("astrobox_id", nullable(string())),
            ("experimental", boolean()),
            ("local_firmware_only", boolean()),
        ],
        &[
            ("primary", string()),
            ("alias", nullable(string())),
            (
                "variants",
                array(object(
                    &[
                        ("model", string()),
                        ("variant", string()),
                        ("default_version", string()),
                        ("canopus", canopus),
                    ],
                    &[],
                )),
            ),
            ("versions", array(string())),
            ("corner_radius", integer()),
            ("buttons", array(string())),
            ("crown", boolean()),
            ("hardware", array(typed::<emulator::HardwareCapability>())),
            (
                "quick_app_notes",
                typed::<std::collections::BTreeMap<String, String>>(),
            ),
        ],
    )
}

fn instance_fields() -> Vec<(&'static str, Value)> {
    vec![
        ("instance", string()),
        ("display_name", string()),
        ("model_name", string()),
        ("model", string()),
        ("version", string()),
        ("screen", dimensions(2)),
        ("astrobox_id", nullable(string())),
        ("running", boolean()),
    ]
}

fn status(started: bool) -> Value {
    let mut fields = instance_fields();
    let error = typed::<emulator::OperationError>();
    let boot = object(
        &[("state", json!({"enum":["starting","ready","failed"]}))],
        &[("error", error.clone())],
    );
    fields.extend([
        ("session",nullable(string())),
        ("debug",boolean()),
        ("boot", nullable(boot)),
        ("boot_generation", nullable(integer())),
        (
            "bluetooth",
            nullable(
                json!({"type":"string","enum":["disconnected","connecting","connected","lost","astrobox"]}),
            ),
        ),
        ("screen_state", nullable(typed::<emulator::ScreenState>())),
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
        optional.push(("preferences", typed::<emulator::guest::GuestPreferences>()));
    } else {
        fields.extend([
            ("config", nullable(typed::<emulator::DeviceConfig>())),
            ("resources", nullable(typed::<emulator::HostResources>())),
            (
                "diagnostics",
                nullable(typed::<emulator::guest::GuestDiagnostics>()),
            ),
            ("faults", nullable(typed::<emulator::faults::FaultReport>())),
            (
                "issues",
                typed::<std::collections::BTreeMap<String, emulator::OperationError>>(),
            ),
        ]);
        optional.extend([
            (
                "hour_cycle",
                nullable(json!({"type":"integer","enum":[12,24]})),
            ),
            ("tasks", nullable(typed::<emulator::guest::GuestTasks>())),
            (
                "storage",
                nullable(typed::<emulator::guest::GuestStorage>()),
            ),
            (
                "debug_connection",
                nullable(object(
                    &[("gdb", integer()), ("uart", integer())],
                    &[("gdb_script", string())],
                )),
            ),
        ]);
    }
    object(&fields, &optional)
}

fn widget() -> Value {
    object(
        &[
            ("id", integer()),
            ("kind", string()),
            (
                "bounds",
                json!({"type":"array","items":{"type":"integer"},"minItems":4,"maxItems":4}),
            ),
        ],
        &[
            ("parent", integer()),
            ("text", string()),
            ("unclipped_bounds", dimensions(4)),
            ("properties", array(typed::<emulator::WidgetProperty>())),
            ("visible", boolean()),
        ],
    )
}

fn device(name: &str) -> Option<Value> {
    let mut fields = vec![("instance", string())];
    match name {
        "emulator_models" => return Some(object(&[("models", array(model()))], &[])),
        "emulator_firmware" => {
            return Some(variants(
                &[],
                [
                    object(&[("cache", typed::<emulator::FirmwareCache>())], &[]),
                    object(&[("removal", typed::<emulator::CacheRemoval>())], &[]),
                ],
            ));
        }
        "emulator_instances" => {
            let issue = typed::<emulator::DeviceIssue>();
            return Some(variants(
                &[],
                [
                    object(
                        &[
                            ("instances", array(object(&instance_fields(), &[]))),
                            ("issues", array(issue)),
                        ],
                        &[],
                    ),
                    object(&instance_fields(), &[]),
                    object(
                        &[
                            ("instance", string()),
                            ("destination", string()),
                            ("model", string()),
                            ("version", string()),
                        ],
                        &[],
                    ),
                    object(
                        &[
                            ("instance", string()),
                            ("reset", boolean()),
                            ("cleanup_error", nullable(string())),
                        ],
                        &[],
                    ),
                    object(&[("instance", string()), ("deleted", boolean())], &[]),
                ],
            ));
        }
        "emulator_config" => fields.push(("config", typed::<emulator::DeviceConfig>())),
        "device_lifecycle" => {
            return Some(variants(
                &fields,
                [
                    status(true),
                    object(&[("paused", boolean()), ("changed", boolean())], &[]),
                    object(&[("stopped", boolean()), ("reason", string())], &[]),
                ],
            ));
        }
        "device_status" => return Some(status(false)),
        "device_logs" => {
            let entry = object(
                &[("time", string()), ("message", string())],
                &[
                    ("task", json!({"type":"integer"})),
                    ("core", string()),
                    ("level", nullable(string())),
                    ("tag", nullable(string())),
                ],
            );
            return Some(variants(
                &fields,
                [
                    object(
                        &[
                            ("session", string()),
                            ("running", boolean()),
                            ("firmware", string()),
                            ("emulator", string()),
                            ("bluetooth", string()),
                        ],
                        &[],
                    ),
                    object(
                        &[
                            ("source", typed::<emulator::LogSource>()),
                            ("live", boolean()),
                            ("entries", array(entry)),
                            (
                                "cursor",
                                nullable(typed::<emulator::guest::GuestLogCursor>()),
                            ),
                            ("gap", boolean()),
                            ("truncated", boolean()),
                        ],
                        &[("path", string())],
                    ),
                ],
            ));
        }
        "device_enable_app_events" => fields.push(("requested", boolean())),
        "device_screenshot" => fields.extend([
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
        "device_interact" => fields.extend([
            ("sent", integer()),
            ("results", array(typed::<emulator::InputStep>())),
        ]),
        "device_hardware" => {
            return Some(variants(
                &fields,
                [
                    object(
                        &[("hardware", array(typed::<emulator::HardwareReading>()))],
                        &[],
                    ),
                    object(&[("accepted", boolean())], &[]),
                    object(
                        &[("peripherals", typed::<emulator::hardware::Peripherals>())],
                        &[],
                    ),
                    object(
                        &[("display", typed::<emulator::hardware::DisplayStatus>())],
                        &[],
                    ),
                    object(
                        &[("haptic", typed::<emulator::hardware::HapticStatus>())],
                        &[],
                    ),
                    object(
                        &[(
                            "optical",
                            typed::<emulator::hardware::optical::OpticalStatus>(),
                        )],
                        &[],
                    ),
                ],
            ));
        }
        "device_audio" => {
            use emulator::hardware::audio::{AudioCursor, PcmFormat};
            use velalab_device_io::audio::Port;
            return Some(variants(
                &fields,
                [
                    object(&[("audio", typed::<crate::audio::Status>())], &[]),
                    object(
                        &[
                            ("queued_bytes", integer()),
                            ("format", typed::<PcmFormat>()),
                        ],
                        &[],
                    ),
                    object(&[("cleared", boolean())], &[]),
                    object(&[("port", typed::<Port>()), ("capture", boolean())], &[]),
                    object(
                        &[
                            ("port", typed::<Port>()),
                            ("local", string()),
                            ("pcm_bytes", integer()),
                            ("format", typed::<PcmFormat>()),
                            ("first", typed::<AudioCursor>()),
                            ("next", typed::<AudioCursor>()),
                            ("lost_frames", integer()),
                        ],
                        &[],
                    ),
                ],
            ));
        }
        "device_settings" => {
            use velalab_device_io::settings::{Key, Value as Input};
            let domain = object(
                &[(
                    "kind",
                    json!({"enum":["switch","mode","brightness","milliseconds","local_time_window"]}),
                )],
                &[
                    ("min", integer()),
                    ("max", integer()),
                    ("automatic", boolean()),
                    ("choices", array(integer())),
                ],
            );
            let entry = object(
                &[
                    ("key", typed::<Key>()),
                    ("writable", boolean()),
                    ("values", domain),
                ],
                &[],
            );
            return Some(variants(
                &fields,
                [
                    object(
                        &[
                            ("entries", array(entry)),
                            (
                                "save_mode",
                                json!({"enum":["submit_all","firmware_managed"]}),
                            ),
                        ],
                        &[],
                    ),
                    object(
                        &[
                            ("key", typed::<Key>()),
                            ("live", nullable(typed::<Input>())),
                            ("published", nullable(typed::<Input>())),
                            (
                                "issues",
                                typed::<std::collections::BTreeMap<String, emulator::OperationError>>(
                                ),
                            ),
                        ],
                        &[(
                            "save",
                            json!({"enum":["confirmed","submitted","firmware_managed"]}),
                        )],
                    ),
                ],
            ));
        }
        "device_set_time" => fields.push(("time_sent", string())),
        "device_companion" => {
            return Some(variants(
                &fields,
                [
                    object(
                        &[(
                            "bluetooth",
                            json!({"type":"string","enum":["connected","disconnected","astrobox"]}),
                        )],
                        &[],
                    ),
                    object(&[("queued", typed::<emulator::phone::Queued>())], &[]),
                    typed::<crate::companion::events::Batch>(),
                ],
            ));
        }
        "device_interconnect" => {
            return Some(variants(
                &fields,
                [
                    object(&[("session", string()), ("queued", integer())], &[]),
                    object(
                        &[
                            ("session", string()),
                            ("package", string()),
                            ("queued_state", typed::<emulator::interconnect::PeerState>()),
                        ],
                        &[],
                    ),
                    typed::<emulator::interconnect::Batch>(),
                ],
            ));
        }
        "device_files" => {
            fields.push(("path", string()));
            return Some(variants(
                &fields,
                [
                    object(&[("stat", typed::<emulator::guest::GuestStat>())], &[]),
                    object(
                        &[
                            (
                                "offline_entries",
                                array(typed::<emulator::offline::Entry>()),
                            ),
                            ("next_offset", nullable(integer())),
                        ],
                        &[],
                    ),
                    object(
                        &[
                            ("entries", array(typed::<emulator::guest::GuestEntry>())),
                            ("next_offset", nullable(integer())),
                        ],
                        &[],
                    ),
                    object(&[("local", string()), ("bytes", integer())], &[]),
                    object(&[("applied", boolean())], &[("to", string())]),
                ],
            ));
        }
        "device_shell" => {
            return Some(variants(
                &fields,
                [
                    object(&[("output", string())], &[]),
                    object(
                        &[("commands", array(string())), ("apps", array(string()))],
                        &[],
                    ),
                ],
            ));
        }
        _ => return None,
    }
    Some(object(&fields, &[]))
}

pub(super) fn schema(name: &str) -> Map<String, Value> {
    if name == "official_emulator" {
        return object(&[("result", json!({}))], &[])
            .as_object()
            .unwrap()
            .clone();
    }
    let Some(Value::Object(schema)) = device(name).or_else(|| packages::schema(name)) else {
        panic!("工具 {name} 缺少输出结构")
    };
    schema
}
