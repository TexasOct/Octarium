mod composition;

fn main() {
    if minipi_terminal_agents::run_hook_helper() {
        return;
    }
    composition::run();
}
