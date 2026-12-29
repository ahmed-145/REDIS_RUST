use crate::{command::Engine, protocol::read_request};
use tokio::{
    io::{AsyncWriteExt, BufReader},
    net::{TcpListener, TcpStream},
};

pub async fn serve(listener: TcpListener) -> std::io::Result<()> {
    let engine = Engine::default();
    loop {
        let (socket, _) = listener.accept().await?;
        tokio::spawn(connection(socket, engine.clone()));
    }
}

async fn connection(socket: TcpStream, engine: Engine) -> std::io::Result<()> {
    let (reader, mut writer) = socket.into_split();
    let mut reader = BufReader::new(reader);
    loop {
        match read_request(&mut reader).await {
            Ok(Some(args)) => writer.write_all(&engine.execute(&args).await).await?,
            Ok(None) => return Ok(()),
            Err(_) => return writer.write_all(b"-ERR protocol error\r\n").await,
        }
    }
}
