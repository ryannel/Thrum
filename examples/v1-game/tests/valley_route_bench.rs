//! Capture-off paired timing on the same moving route as the exact oracle.
mod support {
    pub(crate) mod cooked_endpoint;
}

mod valley_route_support {
    pub(crate) mod valley_route;
}

fn main() {
    valley_route_support::valley_route::run("valley_culling");
}
