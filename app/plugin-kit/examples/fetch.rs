//! `fetch <address>`: one GET, to try https (in the plug-ins' sandbox, say).
fn main() {
    let address = std::env::args().nth(1).unwrap_or_default();
    let Ok(server) = ctnext_plugin_kit::http::Server::parse(&address, 443) else {
        println!("not an address: {address}");
        return;
    };
    match ctnext_plugin_kit::http::request(&server, "GET", "/", None, None, 1 << 20) {
        Ok(a) => println!("status {} ({} bytes)", a.status, a.body.len()),
        Err(e) => println!("error: {e}"),
    }
}
