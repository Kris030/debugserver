use crate::{
    message::{read_string, write_string, Control},
    AppState, SseMessage,
};
use anyhow::anyhow;
use std::{
    collections::{hash_map::Entry, HashMap},
    sync::Arc,
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt, BufWriter},
    net::{TcpListener, TcpStream},
    sync::{mpsc, Notify},
};

pub async fn init(
    state: Arc<AppState>,
    mut ctrl_rx: mpsc::UnboundedReceiver<(String, Control)>,
    disconnect: Arc<Notify>,
) -> anyhow::Result<()> {
    let listener = TcpListener::bind("0.0.0.0:9999").await?;

    loop {
        info!("waiting for new connection");

        let (socket, _) = listener.accept().await?;

        info!("new client connected: {}", socket.peer_addr()?);

        // will "block" this loop for the socket, meaning maximum one pico will be handled at any time
        if let Err(e) = process_socket(socket, &state, &mut ctrl_rx, &disconnect).await {
            error!("error while processing debug socket: {e}");
        }
    }
}

async fn process_socket(
    socket: TcpStream,
    state: &AppState,
    ctrl_rx: &mut mpsc::UnboundedReceiver<(String, Control)>,
    disconnect: &Notify,
) -> anyhow::Result<()> {
    let mut socket = BufWriter::new(socket);

    let id = socket.read_u64_le().await?;
    info!("pico id: {id} ({id:08x})");

    loop {
        tokio::select! {
            mtype = socket.read_u8() => recv_bobot_msg(&mut socket, state, mtype?).await?,

            val = ctrl_rx.recv() => {
                let (name, control) = val.expect("ctrl_rx closed???");

                write_string(&mut socket, &name).await?;
                control.write_to_pico(&mut socket).await?;
            },

            () = disconnect.notified() => {
                info!("disconnecting...");
                return Ok(())
            }
        }

        socket.flush().await?;
    }
}

// read and process a singular message
async fn recv_bobot_msg<R>(socket: &mut R, state: &AppState, mtype: u8) -> anyhow::Result<()>
where
    R: AsyncReadExt + AsyncWriteExt + Unpin,
{
    info!("receiving bobot msg");

    match mtype {
        1 => recv_bobot_log(socket, state).await,
        2 => recv_bobot_controls(socket, state).await,

        t => Err(anyhow!("Invalid message type {t}")),
    }
}

async fn recv_bobot_controls<R>(socket: &mut R, state: &AppState) -> anyhow::Result<()>
where
    R: AsyncReadExt + AsyncWriteExt + Unpin,
{
    info!("receiving bobot controls");
    let len = socket.read_u16_le().await? as u32;
    debug!("count: {len}");

    let mut ctrls: HashMap<String, (u32, Control)> = HashMap::new();
    for i in 0..len {
        let name = read_string(socket).await?;
        debug!("receiving control '{name}'");

        let ctrl = Control::read_from_pico(socket).await?;
        ctrls.insert(name, (i, ctrl));
    }

    let mut hs = state.config.write().await;

    // filter out removed values
    hs.retain(|k, _| ctrls.contains_key(k));

    for (name, (i, control)) in ctrls {
        match hs.entry(name) {
            // new value introduced on the pico
            Entry::Vacant(entry) => {
                entry.insert((i, control));
            }

            // override already exists
            Entry::Occupied(entry) => {
                write_string(socket, entry.key()).await?;
                entry.get().1.write_to_pico(socket).await?;
            }
        };
    }

    socket.flush().await?;
    state.msg_tx.send(SseMessage::ControlsChanged)?;

    Ok(())
}

async fn recv_bobot_log<R>(socket: &mut R, state: &AppState) -> anyhow::Result<()>
where
    R: AsyncReadExt + AsyncWriteExt + Unpin,
{
    let msg = read_string(socket).await?;
    debug!("msg: {msg}");

    state.msg_tx.send(SseMessage::Log(msg))?;

    Ok(())
}
