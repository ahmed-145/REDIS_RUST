use tokio::net::TcpListener;

#[tokio::main]
async fn main() -> std::io::Result<()> {
    let listener = TcpListener::bind("127.0.0.1:7635").await?;
    eprintln!("Listening on {}", listener.local_addr()?);
    redis_like_features::server::serve(listener).await
}
