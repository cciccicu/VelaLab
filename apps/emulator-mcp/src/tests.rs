use super::{Server, error_response};
use emulator::install::ReadbackFailure;
use serde_json::json;

#[test]
fn tools_expose_typed_inputs_defaults_and_outputs() {
    let tools = Server::tools().list_all();
    let readonly = [
        "emulator_models",
        "device_status",
        "device_logs",
        "device_screenshot",
        "device_widget_tree",
    ];
    let actions = [
        ("official_emulator", 23),
        ("emulator_instances", 5),
        ("emulator_firmware", 2),
        ("device_lifecycle", 5),
        ("device_quickapp", 10),
        ("device_watchface", 4),
        ("device_canopus", 9),
        ("device_files", 7),
        ("device_interconnect", 3),
        ("device_hardware", 9),
        ("device_settings", 3),
        ("device_audio", 5),
        ("device_companion", 15),
    ];
    assert_eq!(tools.len(), 23);
    for tool in &tools {
        let output = tool.output_schema.as_ref().unwrap();
        assert_eq!(output["type"], "object", "{}", tool.name);
        assert_eq!(tool.input_schema["type"], "object", "{}", tool.name);
        assert_eq!(
            tool.annotations.as_ref().unwrap().read_only_hint == Some(true),
            readonly.contains(&tool.name.as_ref()),
            "{}",
            tool.name
        );
        if tool.name.starts_with("device_") || tool.name == "emulator_config" {
            assert_eq!(
                tool.input_schema["properties"]["instance"]["type"], "string",
                "{}",
                tool.name
            );
        }
    }
    let tool = |name: &str| tools.iter().find(|t| t.name == name).unwrap();
    let schema = |name: &str| &tool(name).input_schema;
    for (name, n) in actions {
        let options = schema(name)["oneOf"].as_array().unwrap();
        assert_eq!(options.len(), n, "{name}");
        for option in options {
            assert!(
                option["properties"]["action"]["const"].is_string(),
                "{name} {option}"
            );
        }
    }
    assert_eq!(
        schema("device_interact")["properties"]["actions"]["minItems"],
        1
    );
    assert_eq!(
        schema("device_widget_tree")["properties"]["timeout_ms"]["default"],
        0
    );
    assert_eq!(schema("device_status")["additionalProperties"], false);
    for field in ["debug_service", "development_setup"] {
        assert!(
            schema("emulator_config")["properties"][field]
                .get("default")
                .is_none()
        );
    }
    assert_eq!(
        schema("device_interconnect")["oneOf"][1]["not"]["required"],
        json!(["text", "base64"])
    );
    let start = schema("device_lifecycle")["oneOf"]
        .as_array()
        .unwrap()
        .iter()
        .find(|action| action["properties"]["action"]["const"] == "start")
        .unwrap();
    assert_eq!(start["properties"]["wait"]["default"], true);
    assert_eq!(
        schema("device_files")["oneOf"][0]["properties"]["limit"]["default"],
        100
    );
    for name in [
        "emulator_instances",
        "emulator_config",
        "device_lifecycle",
        "device_files",
        "device_shell",
        "device_quickapp",
        "device_watchface",
        "device_canopus",
    ] {
        assert_eq!(
            tool(name).annotations.as_ref().unwrap().destructive_hint,
            Some(true),
            "{name}"
        );
    }
}

#[test]
fn guest_errno_is_preserved_through_context() {
    for (errno, code) in [
        (-2, "path_not_found"),
        (-13, "permission_denied"),
        (-30, "permission_denied"),
        (-16, "busy"),
        (-17, "path_already_exists"),
        (-28, "no_space"),
        (-38, "unsupported"),
        (-5, "guest_error"),
    ] {
        let error = anyhow::Error::new(emulator::guest::GuestError(errno)).context("/data/demo");
        let status = error_response(
            emulator::install::Failure::from(error).into(),
            "device_operation_failed",
        );
        assert_eq!(status["error"], code);
        assert!(status["message"].as_str().unwrap().contains("/data/demo"));
    }
}

#[test]
fn structured_ack_survives_error_context_and_is_never_guessed() {
    let error = anyhow::Error::new(ReadbackFailure {
        id: "demo".into(),
        reboot_required: Some(true),
        reason: "缺少模块列表".into(),
    })
    .context("dev1");
    let status = error_response(
        emulator::install::Failure::from(error).into(),
        "device_operation_failed",
    );
    assert_eq!(status["accepted"], true);
    assert_eq!(status["confirmed"], false);
    assert_eq!(status["reboot_required"], true);
    assert_eq!(status["id"], "demo");
    assert_eq!(status["error"], "readback_failed");
    assert!(status["message"].as_str().unwrap().contains("dev1"));
    let ordinary = anyhow::anyhow!("已获回执只是文本");
    assert_eq!(
        error_response(ordinary, "device_operation_failed"),
        json!({"error":"device_operation_failed","message":"已获回执只是文本"})
    );
}
