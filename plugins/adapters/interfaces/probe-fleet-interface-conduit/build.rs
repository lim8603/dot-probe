fn main() -> Result<(), Box<dyn std::error::Error>> {
    let proto = "proto/conduit.proto";
    // Messages only: the contract rides MQTT, so no gRPC service is generated.
    tonic_build::configure()
        .build_server(false)
        .build_client(false)
        .compile_protos(&[proto], &["proto"])?;
    println!("cargo:rerun-if-changed={proto}");
    Ok(())
}
