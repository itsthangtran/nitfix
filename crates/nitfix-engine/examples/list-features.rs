fn main() {
    for feature in nitfix_engine::features() {
        println!("{}", feature.id().slug());
    }
}
