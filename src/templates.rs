use crate::{AppState, Control};
use askama::Template;
use axum::{
    extract::State,
    http::StatusCode,
    response::{Html, IntoResponse, Response},
    Form,
};
use itertools::Itertools;
use std::{collections::HashMap, sync::Arc};

#[derive(Template)]
#[template(path = "index.html")]
pub(crate) struct Index<'a> {
    controls: Controls<'a>,
}

impl<'a> IntoResponse for Index<'a> {
    fn into_response(self) -> Response {
        let render = self.render();
        match render {
            Ok(s) => Html(s).into_response(),
            Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
        }
    }
}

impl<'a> Index<'a> {
    pub async fn get(state: State<Arc<AppState>>) -> Response {
        let config = state.config.read().await;
        let config = config.iter().sorted_by_cached_key(|(_, (i, _))| *i);

        let ip = local_ip_address::local_ip().expect("No ip...?");

        Index {
            controls: Controls {
                config,
                ip: ip.to_string(),
                oob: false,
            },
        }
        .into_response()
    }
}

#[derive(Template)]
#[template(path = "controls.html")]
pub(crate) struct Controls<'a> {
    pub config: std::vec::IntoIter<(&'a String, &'a (u32, Control))>,
    pub oob: bool,
    pub ip: String,
}
impl<'a> IntoResponse for Controls<'a> {
    fn into_response(self) -> Response {
        let render = self.render();
        match render {
            Ok(s) => Html(s).into_response(),
            Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
        }
    }
}

impl<'a> Controls<'a> {
    pub async fn get(state: State<Arc<AppState>>) -> Response {
        let config = state.config.read().await;
        let config = config.iter().sorted_by_cached_key(|(_, (i, _))| *i);

        let ip = local_ip_address::local_ip().expect("No ip...?");

        Controls {
            config,
            ip: ip.to_string(),
            oob: false,
        }
        .into_response()
    }

    pub async fn post(
        State(state): State<Arc<AppState>>,
        Form(body): Form<HashMap<String, String>>,
    ) {
        if body.len() > 1 {
            warn!("multiple controls updated: {body:?}");
        }

        let mut hs = state.config.write().await;
        for (ctrl_name, ctrl_val) in body {
            let Some(c) = hs.get_mut(&ctrl_name).map(|c| &mut c.1) else {
                error!("Invalid control update received for \"{ctrl_name}\"");
                continue;
            };

            match c {
                Control::Bool { value } => {
                    let b = match &ctrl_val[..] {
                        "on" | "true" => true,
                        "" | "false" => false,

                        _ => {
                            error!("Invalid bool update: {ctrl_val}");
                            continue;
                        }
                    };

                    debug!("{ctrl_name}: {value} => {b}");
                    *value = b;
                }

                Control::Float { value, min, max } => {
                    let Ok(n) = ctrl_val.parse() else {
                        error!("Invalid float update: {ctrl_val}");
                        continue;
                    };

                    if *min <= n && n <= *max {
                        debug!("{ctrl_name}: {value} => {n}");
                        *value = n;
                    } else {
                        warn!("Out of bound control");
                    }
                }

                Control::Int { value, min, max } => {
                    let Ok(n) = ctrl_val.parse() else {
                        error!("Invalid int update: {ctrl_val}");
                        continue;
                    };

                    if *min <= n && n <= *max {
                        debug!("{ctrl_name}: {value} => {n}");
                        *value = n;
                    } else {
                        warn!("Out of bound control");
                    }
                }

                Control::Color(rgb) => {
                    let c = bracket_color::rgb::RGB::from_hex(&ctrl_val);

                    if let Ok(c) = c {
                        debug!("{ctrl_name}: {rgb:?} => {c:?}");
                        *rgb = c;
                    } else {
                        error!("Invalid color update: {ctrl_val}");
                    }
                }
            }

            state
                .ctrl_tx
                .send((ctrl_name, c.clone()))
                .expect("Control update channel closed");
        }
    }
}
