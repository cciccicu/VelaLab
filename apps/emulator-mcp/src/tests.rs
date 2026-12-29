use super::{Server, error_response};
use emulator::install::ReadbackFailure;
use serde_json::json;

#[test]
fn tools_expose_typed_inputs_defaults_and_outputs() {
    let tools = Server::tools().list_all();
    for tool in &tools {
        let output = tool.output_schema.as_ref().unwrap();
        assert_eq!(output["type"], "object", "{}", tool.name);
        assert!(
            !output["properties"].as_object().unwrap().is_empty(),
            "{}",
            tool.name
        );
    }
    let tool = |name: &str| tools.iter().find(|t| t.name == name).unwrap();
    let schema = |name: &str| &tool(name).input_schema;
    assert_eq!(
        schema("device_start")["properties"]["wait"]["default"],
        true
    );
    assert_eq!(
        schema("device_install")["properties"]["instances"]["minItems"],
        1
    );
    assert_eq!(
        schema("emulator_create_instance")["properties"]["preset"]["type"],
        "string"
    );
    assert_eq!(
        schema("device_input")["properties"]["actions"]["minItems"],
        1
    );
    assert_eq!(
        schema("device_widget_tree")["properties"]["timeout_ms"]["default"],
        0
    );
    for name in ["emulator_list_presets", "emulator_list_instances"] {
        assert!(schema(name)["properties"]["query"].is_object());
    }
    assert_eq!(schema("device_status")["additionalProperties"], false);
    for (name, field) in [
        ("device_start", "debug"),
        ("device_restart", "debug"),
        ("device_logs", "online"),
        ("device_install", "if_changed"),
        ("guest_transfer", "replace"),
        ("guest_diagnostics", "tasks"),
        ("quickapp_list", "runtime"),
    ] {
        assert_eq!(
            schema(name)["properties"][field]["default"],
            false,
            "{name}"
        );
    }
    assert_eq!(schema("guest_files")["properties"]["limit"]["default"], 100);
    for name in ["guest_files", "guest_diagnostics", "device_faults"] {
        assert_eq!(
            tool(name).annotations.as_ref().unwrap().read_only_hint,
            Some(true)
        );
    }
    for name in [
        "guest_configure",
        "guest_transfer",
        "guest_edit",
        "guest_shell",
        "quickapp_data",
        "quickapp_stop",
        "quickapp_restart",
        "emulator_delete_instance",
        "quickapp_uninstall",
        "watchface_uninstall",
        "canopus_uninstall",
    ] {
        assert_eq!(
            tool(name).annotations.as_ref().unwrap().destructive_hint,
            Some(true),
            "{name}"
        );
    }
    assert_eq!(
        tool("device_status")
            .annotations
            .as_ref()
            .unwrap()
            .read_only_hint,
        Some(true)
    );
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
        let status = error_response(error, "device_operation_failed");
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
    let status = error_response(error, "device_operation_failed");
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
