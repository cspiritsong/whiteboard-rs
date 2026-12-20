fn main() {
    whiteboard_rs::rpc::run(std::io::stdin().lock(), std::io::stdout().lock());
}
