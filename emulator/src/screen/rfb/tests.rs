use super::*;
use tokio::net::TcpListener;

#[tokio::test]
async fn palette_reuse_coloured_rectangles_and_edge_tiles() -> Result<()> {
    let mut data = &[
        // First 16×2 tile. A foreground strip covers x=1..16 on the second row.
        14, 1, 2, 3, 0, 4, 5, 6, 0, 1, 0x11, 0xe0,
        // Reuse both colours in a 16×2 tile. Then two coloured subrectangles.
        8, 1, 0x10, 0x01, 24, 2, 7, 8, 9, 0, 0, 0x11, 10, 11, 12, 0, 0x11, 0,
    ][..];
    let mut buffer = vec![99; 36 * 4 * 3];
    hextile::read(&mut data, &mut buffer, 36, 1..35, 1..3).await?;
    assert!(data.is_empty());
    let mut expected = vec![[99; 3]; 36 * 4];
    for y in [1, 2] {
        let row = &mut expected[y * 36..][..36];
        row[1..35].fill([1, 2, 3]);
        row[18] = [4, 5, 6];
        row[33..35].fill([7, 8, 9]);
    }
    expected[74..89].fill([4, 5, 6]);
    expected[106] = [10, 11, 12];
    assert_eq!(buffer, expected.as_flattened());
    Ok(())
}

#[tokio::test]
async fn malformed_or_truncated_tiles_fail_before_publishing() {
    let mut frame = [0; 64 * 3];
    for mut bad in [
        &[0][..],                                     // missing background
        &[2, 1, 2, 3, 0, 8, 1, 0, 0],                 // missing foreground
        &[0x20],                                      // reserved bit
        &[0x10],                                      // coloured without subrectangles
        &[0x1c],                                      // coloured with foreground
        &[1, 0],                                      // incomplete raw tile
        &[26, 1, 2, 3, 0, 1, 4, 5, 6, 0],             // missing coordinates
        &[14, 1, 2, 3, 0, 4, 5, 6, 0, 1, 0xf0, 0x10], // too wide
        &[14, 1, 2, 3, 0, 4, 5, 6, 0, 1, 0, 1],       // too tall
    ] {
        assert!(
            hextile::read(&mut bad, &mut frame, 64, 0..32, 0..1)
                .await
                .is_err()
        );
    }
    let mut after_raw = vec![2, 1, 2, 3, 0, 1];
    after_raw.extend([0; 16 * 4]);
    after_raw.push(0);
    let mut after_colour = &[
        6, 1, 2, 3, 0, 4, 5, 6, 0, 24, 1, 7, 8, 9, 0, 0, 0, 8, 1, 0, 0,
    ][..];
    for data in [&mut after_raw.as_slice(), &mut after_colour] {
        assert!(
            hextile::read(data, &mut frame, 64, 0..48, 0..1)
                .await
                .is_err()
        );
    }
}

async fn handshake(server: &mut TcpStream, w: u16, h: u16) -> Result<()> {
    let version = b"RFB 003.008\n";
    server.write_all(version).await?;
    server.write_all(&[1, 1, 0, 0, 0, 0]).await?;
    server.write_u16(w).await?;
    server.write_u16(h).await?;
    server.write_all(&[0; 20]).await?;
    let mut reply = [0; 42];
    server.read_exact(&mut reply).await?;
    assert_eq!(&reply[..12], version);
    assert_eq!(&reply[12..14], &[1, 1]);
    assert_eq!(
        &reply[14..34],
        &[
            0, 0, 0, 0, 32, 24, 0, 1, 0, 255, 0, 255, 0, 255, 0, 8, 16, 0, 0, 0
        ]
    );
    assert_eq!(&reply[34..], &[2, 0, 0, 1, 0, 0, 0, 5]);
    Ok(())
}

fn rectangle(fields: [u16; 4], encoding: i32) -> Vec<u8> {
    let mut message = vec![0, 0, 0, 1];
    for value in fields {
        message.extend(value.to_be_bytes());
    }
    message.extend(encoding.to_be_bytes());
    message
}

#[tokio::test]
async fn full_then_incremental_preserves_received_frames_and_skips_padding() -> Result<()> {
    let model = Model::find("q66")?;
    let [width, height] = model.screen;
    let wire = width.next_multiple_of(16);
    assert!(wire > width);
    let listener = TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0)).await?;
    let port = listener.local_addr()?.port();
    let server = async {
        let (mut io, _) = listener.accept().await?;
        handshake(&mut io, wire, height).await?;
        // A bell and clipboard announcement can precede an update.
        io.write_all(&[2, 3, 0, 0, 0, 0, 0, 0, 1, 42]).await?;
        let mut full = rectangle([0, 0, wire, height], 5);
        full.extend([2, 6, 7, 8, 0]);
        let tiles = (wire / 16) * height.div_ceil(16);
        full.resize(full.len() + usize::from(tiles) - 1, 0);
        let mut edge = rectangle([width - 1, 0, 2, 1], 5);
        edge.extend([1, 9, 8, 7, 0, 1, 1, 1, 0]);
        let unsupported = rectangle([0, 0, 1, 1], 0);
        for (i, update) in [full, edge, unsupported].iter().enumerate() {
            let mut request = [0; 10];
            io.read_exact(&mut request).await?;
            assert_eq!(&request[..6], &[3, u8::from(i > 0), 0, 0, 0, 0]);
            assert_eq!(&request[6..8], &wire.to_be_bytes());
            assert_eq!(&request[8..], &height.to_be_bytes());
            io.write_all(update).await?;
        }
        Ok::<_, anyhow::Error>(())
    };
    let client = async {
        let mut viewer = Viewer::open(port, model, true).await?;
        let full = viewer.next().await?;
        let edge = viewer.next().await?;
        let expected = [6, 7, 8].repeat(usize::from(width) * usize::from(height));
        assert_eq!(&*full.rgb, &expected);
        let mut updated = expected;
        updated[3 * usize::from(width - 1)..][..3].copy_from_slice(&[9, 8, 7]);
        assert_eq!(&*edge.rgb, &updated);
        assert!(
            viewer
                .next()
                .await
                .unwrap_err()
                .to_string()
                .contains("不支持的 RFB 编码")
        );
        Ok::<_, anyhow::Error>(())
    };
    tokio::try_join!(client, server)?;
    Ok(())
}
