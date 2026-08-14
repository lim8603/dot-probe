fn main() -> Result<(), Box<dyn std::error::Error>> {
    let proto_dir = "..";
    let protos = &[
        format!("{proto_dir}/common.proto"),
        format!("{proto_dir}/solution.proto"),
        format!("{proto_dir}/fleet.proto"),
        format!("{proto_dir}/simulation.proto"),
        format!("{proto_dir}/agent.proto"),
        format!("{proto_dir}/managed_sw.proto"),
        format!("{proto_dir}/order.proto"),
        format!("{proto_dir}/ordersim.proto"),
        format!("{proto_dir}/fleet_signal.proto"),
    ];

    tonic_build::configure()
        .build_server(true)
        .build_client(true)
        .compile_protos(protos, &[proto_dir])?;

    // Re-run if any .proto file changes
    for proto in protos {
        println!("cargo:rerun-if-changed={proto}");
    }

    Ok(())
}
