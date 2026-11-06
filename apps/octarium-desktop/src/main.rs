mod composition;

fn main() {
    if octarium_terminal_agents::run_hook_helper() {
        return;
    }
    composition::run();
}
