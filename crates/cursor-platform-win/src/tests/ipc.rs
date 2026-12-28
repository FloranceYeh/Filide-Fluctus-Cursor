use crate::ipc::ImportPipeServer;

#[test]
fn dropping_idle_import_pipe_server_wakes_and_joins_worker() {
    let server = ImportPipeServer::start();
    drop(server);
}
