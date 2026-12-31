use super::{array, boolean, integer, nullable, object, string, typed, variants};
use emulator::install::{InstallStatus, VerifiedFiles};
use serde_json::{Value, json};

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

fn deployment() -> Value {
    object(
        &[
            ("id", string()),
            (
                "status",
                json!({"type":"string","enum":["accepted","confirmed"]}),
            ),
            ("reboot_required", nullable(boolean())),
            ("observed", nullable(typed::<emulator::Module>())),
            (
                "result",
                json!({"type":"string","enum":["accepted","queued","running","completed","reboot_required"]}),
            ),
        ],
        &[("requested_version", integer()), ("target_id", string())],
    )
}

fn install(mut fields: Vec<(&str, Value)>) -> Value {
    fields.push(("status", typed::<InstallStatus>()));
    object(&fields, &[("verification", typed::<VerifiedFiles>())])
}

pub(super) fn schema(name: &str) -> Option<Value> {
    let common = [("instance", string())];
    Some(match name {
        "device_quickapp" => {
            let app = object(
                &[
                    ("name", string()),
                    ("package", string()),
                    ("version", integer()),
                ],
                &[],
            );
            variants(
                &common,
                [
                    typed::<emulator::QuickApps>(),
                    install(vec![
                        ("package", string()),
                        ("version", integer()),
                        ("observed", nullable(app)),
                    ]),
                    object(&[("package", string()), ("queued", boolean())], &[]),
                    object(
                        &[
                            ("package", string()),
                            ("outcome", typed::<emulator::StopOutcome>()),
                        ],
                        &[],
                    ),
                    object(&[("package", string()), ("pid", integer())], &[]),
                    object(
                        &[
                            ("package", string()),
                            ("removed", boolean()),
                            ("confirmed", boolean()),
                        ],
                        &[],
                    ),
                    object(
                        &[
                            ("package", string()),
                            ("data", typed::<emulator::guest::GuestAppData>()),
                        ],
                        &[],
                    ),
                    object(
                        &[
                            ("package", string()),
                            ("transfer", typed::<emulator::guest::GuestDataTransfer>()),
                        ],
                        &[],
                    ),
                    object(
                        &[("package", string()), ("removed_entries", integer())],
                        &[],
                    ),
                ],
            )
        }
        "device_watchface" => variants(
            &common,
            [
                object(&[("watchfaces", array(watchface()))], &[]),
                install(vec![("watchface", watchface())]),
                object(
                    &[
                        ("id", string()),
                        ("current", boolean()),
                        ("confirmed", boolean()),
                    ],
                    &[],
                ),
                object(
                    &[
                        ("id", string()),
                        ("removed", boolean()),
                        ("confirmed", boolean()),
                    ],
                    &[],
                ),
            ],
        ),
        "device_canopus" => variants(
            &common,
            [
                typed::<emulator::CanopusStatus>(),
                deployment(),
                object(
                    &[
                        ("development", json!({"type":"object"})),
                        ("completed", boolean()),
                    ],
                    &[],
                ),
            ],
        ),
        _ => return None,
    })
}
