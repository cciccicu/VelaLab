use super::{array, boolean, integer, nullable, object, string};
use serde_json::{Value, json};

fn quickapp() -> Value {
    object(
        &[
            ("name", string()),
            ("package", string()),
            ("version", integer()),
        ],
        &[
            ("pid", nullable(integer())),
            ("last_state", nullable(string())),
            ("last_transition", nullable(string())),
            ("pages", array(string())),
            ("page_shown", nullable(boolean())),
        ],
    )
}

fn watchface() -> Value {
    object(
        &[
            ("id", string()),
            ("title", nullable(string())),
            ("current", nullable(boolean())),
            ("version_code", nullable(integer())),
        ],
        &[],
    )
}

fn module() -> Value {
    object(
        &[
            ("id", string()),
            ("slot", integer()),
            ("version", integer()),
            ("state", integer()),
            ("state_name", string()),
            ("enabled", nullable(boolean())),
            ("lifecycle_class", integer()),
            ("flags", integer()),
            ("has_previous", boolean()),
            ("update_pending", boolean()),
            ("activation_error", integer()),
        ],
        &[],
    )
}

fn deployment() -> Value {
    object(
        &[
            ("instance", string()),
            ("id", string()),
            ("accepted", boolean()),
            ("confirmed", boolean()),
            ("reboot_required", nullable(boolean())),
            ("observed", nullable(module())),
            (
                "result",
                json!({"type":"string","enum":["accepted","queued","running","completed","reboot_required"]}),
            ),
        ],
        &[("requested_version", integer()), ("target_id", string())],
    )
}

fn install() -> Value {
    let artifact = json!({"oneOf":[
        object(&[
            ("kind", json!({"type":"string","const":"quickapp"})),
            ("path", string()), ("package", string()), ("version_code", integer()),
        ], &[]),
        object(&[
            ("kind", json!({"type":"string","enum":["watchface","canopus"]})),
            ("path", string()), ("id", string()), ("version_code", nullable(integer())),
        ], &[]),
    ]});
    // A readback failure can still carry a partial receipt alongside the error.
    let mut receipt = object(
        &[("accepted", nullable(boolean())), ("confirmed", boolean())],
        &[
            (
                "verification",
                object(
                    &[
                        ("skipped", boolean()),
                        ("files", integer()),
                        ("bytes", integer()),
                    ],
                    &[],
                ),
            ),
            ("app", nullable(quickapp())),
            ("watchface", watchface()),
            ("id", string()),
            ("reboot_required", nullable(boolean())),
            ("observed", nullable(module())),
            ("result", string()),
            ("requested_version", integer()),
            ("target_id", string()),
        ],
    );
    receipt["oneOf"] = json!([
        {"required":["app"]}, {"required":["watchface"]}, {"required":["id","reboot_required"]}
    ]);
    let mut device = object(
        &[("instance", string())],
        &[
            ("result", receipt),
            ("error", string()),
            ("message", string()),
        ],
    );
    device["anyOf"] = json!([{"required":["result"]}, {"required":["error","message"]}]);
    object(
        &[
            ("artifact", artifact),
            ("devices", array(device)),
            ("failed", integer()),
        ],
        &[],
    )
}

pub(super) fn schema(name: &str) -> Option<Value> {
    let mut fields = vec![("instance", string())];
    match name {
        "device_install" => return Some(install()),
        "quickapp_list" => {
            fields.push(("quickapps", array(quickapp())));
            return Some(object(&fields, &[("log_error", nullable(string()))]));
        }
        "quickapp_stop" => fields.extend([
            ("package", string()),
            ("changed", boolean()),
            ("stopped", boolean()),
        ]),
        "quickapp_restart" => fields.extend([("package", string()), ("pid", integer())]),
        "quickapp_data" => {
            fields.push(("package", string()));
            return Some(object(
                &fields,
                &[
                    (
                        "data",
                        json!(schemars::schema_for!(emulator::guest::GuestAppData)),
                    ),
                    ("removed", integer()),
                    (
                        "transfer",
                        json!(schemars::schema_for!(emulator::guest::GuestDataTransfer)),
                    ),
                ],
            ));
        }
        "quickapp_launch" => fields.extend([("package", string()), ("sent", boolean())]),
        "quickapp_uninstall" => fields.extend([
            ("package", string()),
            ("removed", boolean()),
            ("confirmed", boolean()),
        ]),
        "watchface_list" => fields.push(("watchfaces", array(watchface()))),
        "watchface_select" => fields.extend([
            ("id", string()),
            ("current", boolean()),
            ("confirmed", boolean()),
        ]),
        "watchface_uninstall" => fields.extend([
            ("id", string()),
            ("removed", boolean()),
            ("confirmed", boolean()),
        ]),
        "canopus_status" => fields.push((
            "environment",
            json!(schemars::schema_for!(emulator::install::CanopusEnvironment)),
        )),
        "canopus_info" => fields.extend([
            ("target_id", nullable(string())),
            ("framework_revision", integer()),
            ("module_count", integer()),
            ("safe_mode", boolean()),
            ("safe_mode_reason", integer()),
            ("error_code", integer()),
        ]),
        "canopus_list" => fields.push(("modules", array(module()))),
        "canopus_manage" | "canopus_uninstall" => return Some(deployment()),
        _ => return None,
    }
    Some(object(&fields, &[]))
}
