// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Yago Roberto Reis Costa
//! Precisa dos arquivos que `scripts/motores.sh` baixa.
mod comum;

use std::path::{Path, PathBuf};

use image::{DynamicImage, GenericImageView, Rgba, RgbaImage, imageops};
use nucleo::Erro;
use nucleo::conv::formatos::alvos;
use nucleo::conversor::{Opcoes, converter, pdf_com_texto};
use nucleo::ferramentas::organizar;
use nucleo::imagem;
use nucleo::pdf::{abrir, buscar, desenhar, html_para_pdf, tamanhos};
use nucleo::reconhecer::{Motores, precisa};

use comum::*;

fn motores() -> Motores {
    let p = Path::new(env!("CARGO_MANIFEST_DIR")).join("../motores");
    Motores::em(&p.canonicalize().expect("rode scripts/motores.sh antes"))
}

fn conv_com(e: &Path, alvo: &str, op: &Opcoes) -> Result<Vec<PathBuf>, Erro> {
    let s = e.parent().unwrap().join("saida");
    std::fs::create_dir_all(&s).unwrap();
    converter(e, alvo, &s, op, &motores(), &mut |_, _, _| true)
}

fn conv(e: &Path, alvo: &str) -> Vec<PathBuf> {
    conv_com(e, alvo, &Opcoes::default()).unwrap_or_else(|x| panic!("{} para {alvo}: {x}", e.display()))
}

fn um(e: &Path, alvo: &str) -> PathBuf {
    let r = conv(e, alvo);
    assert_eq!(r.len(), 1, "{r:?}");
    r.into_iter().next().unwrap()
}

fn ler(p: &Path) -> String {
    std::fs::read_to_string(p).unwrap()
}

fn escrever(p: PathBuf, t: &str) -> PathBuf {
    std::fs::write(&p, t).unwrap();
    p
}

fn entradas(p: &Path) -> Vec<String> {
    let z = zip::ZipArchive::new(std::fs::File::open(p).unwrap()).unwrap();
    z.file_names().map(|n| n.unwrap().into_owned()).collect()
}

/// Folha digitalizada: o texto só existe como pontos. [graus] é a inclinação do papel.
fn folha(p: &Path, nome: &str, graus: f32, quartos: usize) -> PathBuf {
    let h = "<html><head><style>@page{margin:60pt}body{font-family:sans-serif;font-size:14pt;margin:0}h1{font-size:25pt}td{padding:4pt 120pt 4pt 0}</style></head><body>\
        <h1>Relatório de sondagem</h1><p>A fundação será executada em estacas hélice contínua,<br/>com três furos de quinze metros de profundidade média.</p>\
        <table><tr><td>Furo</td><td>Cota</td></tr><tr><td>SP-01</td><td>12,50</td></tr><tr><td>SP-02</td><td>13,75</td></tr></table></body></html>";
    let base = p.join(format!("{nome} base.pdf"));
    html_para_pdf(h, &base, false).unwrap();
    let i = desenhar(&abrir(&base).unwrap(), 0, 2.08).unwrap().girada(quartos);
    let (w, h) = (i.w as u32, i.h as u32);
    let (s, c) = graus.to_radians().sin_cos();
    let img = imagem::de_rgb(i).unwrap().to_rgba8();
    let r = RgbaImage::from_fn(w, h, |x, y| {
        let (dx, dy) = (x as f32 - w as f32 / 2.0, y as f32 - h as f32 / 2.0);
        let (ox, oy) = (dx * c + dy * s + w as f32 / 2.0, -dx * s + dy * c + h as f32 / 2.0);
        let q = imageops::interpolate_bilinear(&img, ox, oy).unwrap_or(Rgba([255; 4]));
        Rgba([(q[0] as f32 * 0.93) as u8, (q[1] as f32 * 0.92) as u8, (q[2] as f32 * 0.9) as u8, 255])
    });
    let f = p.join(format!("{nome}.jpg"));
    std::fs::write(&f, imagem::codificar(&DynamicImage::ImageRgba8(r), "jpg", 80).unwrap()).unwrap();
    f
}

/// Cada formato que a tela oferece para cada tipo de arquivo precisa funcionar e gerar um arquivo que abre.
#[test]
fn todas_as_combinacoes_oferecidas() {
    let p = pasta("combinacoes");
    let csv = escrever(p.join("Armaduras.csv"), "Bitola;Peso (kg/m)\n10,0;0,617\n12,5;0,963\n");
    let md = escrever(p.join("Notas.md"), "# Obra\n\nAção: **conferir** o cobrimento.\n\n- um\n- dois\n\n| a | b |\n|---|---|\n| 1 | 2 |\n");
    let com_tabela = p.join("Com tabela.pdf");
    std::fs::copy(um(&csv, "pdf"), &com_tabela).unwrap();
    let epub = p.join("Manual.epub");
    std::fs::copy(um(&md, "epub"), &epub).unwrap();
    let svg = escrever(
        p.join("Placa.svg"),
        "<svg xmlns='http://www.w3.org/2000/svg' width='400' height='200'><rect width='400' height='200' fill='#eee'/>\
         <text x='20' y='60' font-size='24'>Bitola</text><text x='220' y='60' font-size='24'>Peso</text>\
         <text x='20' y='100' font-size='24'>10,0</text><text x='220' y='100' font-size='24'>0,617</text>\
         <text x='20' y='140' font-size='24'>12,5</text><text x='220' y='140' font-size='24'>0,963</text></svg>",
    );
    let fb2 = escrever(
        p.join("Livro.fb2"),
        "<?xml version='1.0' encoding='utf-8'?><FictionBook xmlns='http://www.gribuser.ru/xml/fictionbook/2.0'><body><section><title><p>Capítulo</p></title><p>Era uma vez uma viga.</p></section></body></FictionBook>",
    );
    let lista = [
        com_tabela,
        epub,
        fb2,
        svg,
        folha(&p, "Foto", 0.0, 0),
        escrever(p.join("Lista.txt"), "Título\n\nPrimeiro parágrafo.\n"),
        md,
        escrever(p.join("Pagina.html"), "<h1>Oi</h1><p>Texto</p>"),
        csv,
        escrever(p.join("Dados.json"), "[{\"a\":1,\"b\":\"x\"}]"),
        escrever(p.join("Fala.srt"), "1\n00:00:01,000 --> 00:00:02,000\nOlá\n"),
    ];
    let mut falhas = Vec::new();
    for e in &lista {
        for f in alvos(e.to_str().unwrap()) {
            match conv_com(e, f.id, &Opcoes::default()) {
                Err(x) => falhas.push(format!("{} para {}: {x}", e.display(), f.id)),
                Ok(r) => falhas.extend(r.iter().filter(|s| !confere(s, f.id)).map(|s| format!("{} não abre", s.display()))),
            }
        }
    }
    assert!(falhas.is_empty(), "{}", falhas.join("\n"));
}

/// O arquivo tem a extensão pedida e o conteúdo dela.
fn confere(p: &Path, alvo: &str) -> bool {
    p.extension().is_some_and(|e| e == alvo)
        && match alvo {
            "pdf" | "svg" | "epub" => abrir(p).is_ok_and(|d| d.page_count().is_ok_and(|n| n > 0)),
            "jpg" | "png" | "webp" => imagem::abrir(p).is_ok_and(|i| i.width() > 100),
            "docx" => entradas(p).iter().any(|n| n == "word/document.xml"),
            "xlsx" => entradas(p).iter().any(|n| n == "xl/workbook.xml"),
            _ => std::fs::read_to_string(p).is_ok_and(|t| !t.trim().is_empty()),
        }
}

#[test]
fn pdf_vira_texto_com_titulos_links_e_respostas() {
    let p = pasta("texto");
    let f = pdf(p.join("Boletim.pdf"), 2, "Sondagem");
    let md = ler(&um(&f, "md"));
    assert!(md.lines().any(|l| l.starts_with('#') && l.contains("Sondagem SP-01")), "{md}");
    assert!(md.contains("Concreto armado: fck 30 MPa"), "{md}");
    // O que está preenchido no formulário também é conteúdo
    let t = ler(&um(&formulario(p.join("Ficha.pdf")), "txt"));
    assert!(t.contains("Primeira folha") && t.contains("SEGREDO campo"), "{t}");
    // O link sobrevive à ida para o PDF e à volta
    let l = escrever(p.join("Link.md"), "# Um\n\nVeja o [manual](https://exemplo.org/a) da obra.\n");
    let volta = ler(&um(&um(&l, "pdf"), "md"));
    assert!(volta.contains("[manual](https://exemplo.org/a)"), "{volta}");
}

#[test]
fn texto_vira_pdf_com_acentos_e_deita_a_tabela_larga() {
    let p = pasta("para pdf");
    let f = um(&escrever(p.join("Obra.md"), "# Obra\n\nAção: conferir o cobrimento, já.\n"), "pdf");
    assert!(texto_de(&f).contains("Ação: conferir o cobrimento, já."));
    let larga = um(&escrever(p.join("Larga.csv"), "a;b;c;d;e;f;g;h\n1;2;3;4;5;6;7;8\n"), "pdf");
    let (w, h) = tamanhos(&abrir(&larga).unwrap()).unwrap()[0];
    assert!(w > h, "{w} x {h}");
}

#[test]
fn csv_usa_o_separador_escolhido_e_nada_e_trocado() {
    let p = pasta("csv");
    let f = escrever(p.join("P.json"), "[{\"Bitola\":\"10,0\",\"Peso\":\"0,617\"}]");
    let a = um(&f, "csv");
    assert!(ler(&a).starts_with("\u{FEFF}Bitola;Peso"), "{}", ler(&a));
    let b = conv_com(&f, "csv", &Opcoes { separador: ',', ..Default::default() }).unwrap();
    assert!(ler(&b[0]).contains("Bitola,Peso"));
    assert_ne!(a, b[0]);
    assert!(ler(&a).contains("Bitola;Peso"), "o primeiro resultado precisa ficar como estava");
}

#[test]
fn cada_pagina_vira_um_arquivo_e_cancelar_nao_deixa_nada() {
    let p = pasta("paginas em imagem");
    let f = pdf(p.join("Doze.pdf"), 12, "Folha");
    let r = conv_com(&f, "png", &Opcoes { dpi: 72, ..Default::default() }).unwrap();
    let nomes: Vec<_> = r.iter().map(|x| x.file_name().unwrap().to_str().unwrap()).collect();
    assert_eq!((nomes.len(), nomes[0], nomes[11]), (12, "Doze - 01.png", "Doze - 12.png"));
    assert_eq!(imagem::abrir(&r[0]).unwrap().dimensions(), (595, 842));
    let s = p.join("cancelada");
    std::fs::create_dir_all(&s).unwrap();
    let e = converter(&f, "jpg", &s, &Opcoes::default(), &motores(), &mut |_, i, _| i < 3);
    assert_eq!(e, Err(Erro::Cancelado));
    assert_eq!(std::fs::read_dir(&s).unwrap().count(), 0);
}

#[test]
fn imagem_vai_na_posicao_certa_e_sem_fundo_preto() {
    let p = pasta("imagens");
    let transparente = p.join("Transp.png");
    std::fs::write(&transparente, png(200, 100, |_, _| [0, 0, 0, 0])).unwrap();
    for alvo in ["jpg", "pdf"] {
        let r = um(&transparente, alvo);
        let c = if alvo == "jpg" { imagem::abrir(&r).unwrap().get_pixel(20, 20).0[0] } else { desenhar(&abrir(&r).unwrap(), 0, 1.0).unwrap().ponto(20, 20)[0] };
        assert!(c > 245, "{alvo}: {c}");
    }
    // Foto deitada na memória da câmera, com a marca de que foi tirada em pé
    let i = DynamicImage::ImageRgba8(RgbaImage::from_fn(300, 200, |x, _| if x < 150 { Rgba([200, 20, 20, 255]) } else { Rgba([20, 20, 200, 255]) }));
    let j = imagem::codificar(&i, "jpg", 90).unwrap();
    let mut exif = vec![0xFF, 0xD8, 0xFF, 0xE1, 0, 34];
    exif.extend(b"Exif\0\0MM\0*\0\0\0\x08\0\x01\x01\x12\0\x03\0\0\0\x01\0\x06\0\0\0\0\0\0");
    exif.extend(&j[2..]);
    let f = p.join("Em pé.jpg");
    std::fs::write(&f, exif).unwrap();
    let r = imagem::abrir(&um(&f, "png")).unwrap();
    assert_eq!(r.dimensions(), (200, 300));
    assert!(r.get_pixel(100, 30).0[0] > 150, "o lado esquerdo vai para cima");
    let d = desenhar(&abrir(&um(&f, "pdf")).unwrap(), 0, 1.0).unwrap();
    assert!(d.h > d.w && d.ponto(d.w / 2, 30)[0] > 150);
    // A figura do PDF vai para o Word em pé também
    assert!(entradas(&um(&um(&f, "pdf"), "docx")).iter().any(|n| n.starts_with("word/media/")));
}

#[test]
fn markdown_leva_as_figuras_da_pasta_e_so_elas() {
    let p = pasta("vizinhas");
    std::fs::create_dir_all(p.join("obra/fotos")).unwrap();
    std::fs::write(p.join("obra/fotos/a b.png"), png(80, 80, |_, _| [10, 90, 10, 255])).unwrap();
    std::fs::write(p.join("fora.png"), png(80, 80, |_, _| [90, 10, 10, 255])).unwrap();
    let f = escrever(p.join("obra/Nota.md"), "# Um\n\n![dentro](fotos/a%20b.png)\n\n![fora](../fora.png)\n");
    let h = ler(&um(&f, "html"));
    assert_eq!(h.matches("data:image/png").count(), 1, "{h}");
}

#[test]
fn o_que_nao_da_certo_avisa() {
    let p = pasta("avisos");
    let e = |f: &Path, alvo| conv_com(f, alvo, &Opcoes::default()).unwrap_err().to_string();
    let azul = p.join("Azul.png");
    std::fs::write(&azul, png(400, 300, |_, _| [20, 40, 200, 255])).unwrap();
    assert_eq!(e(&azul, "txt"), "Não encontrei texto neste arquivo.");
    assert_eq!(e(&azul, "xlsx"), "Não encontrei nenhuma tabela neste arquivo.");
    assert_eq!(e(&escrever(p.join("Ruim.epub"), "isto não é um livro"), "md"), "O arquivo está danificado.");
    assert!(e(&escrever(p.join("Ruim.jpg"), "isto não é uma foto"), "png").starts_with("Não foi possível abrir este arquivo"));
    assert_eq!(e(&escrever(p.join("Planta.dwg"), "x"), "pdf"), "Este tipo de arquivo ainda não pode ser convertido.");
    assert_eq!(std::fs::read_dir(p.join("saida")).unwrap().count(), 0, "uma falha não deixa arquivo");
}

// ---------- Reconhecimento de texto ----------

#[test]
fn digitalizacao_vira_word_editavel() {
    let p = pasta("digitalizada");
    let f = p.join("Torta.pdf");
    std::fs::copy(um(&folha(&p, "Folha torta", 1.2, 0), "pdf"), &f).unwrap();
    let md = ler(&um(&f, "md"));
    assert!(md.lines().any(|l| l.starts_with('#') && l.contains("Relatório de sondagem")), "{md}");
    assert!(md.contains("fundação será executada em estacas hélice contínua"), "{md}");
    assert!(md.contains("| SP-02 | 13,75 |"), "{md}");
    let media = |p: &Path| entradas(p).iter().any(|n| n.starts_with("word/media/"));
    assert!(!media(&um(&f, "docx")));
    assert!(media(&conv_com(&f, "docx", &Opcoes { ocr: false, ..Default::default() }).unwrap()[0]));
}

/// O texto invisível precisa cair em cima do texto da imagem, também com a página girada no PDF.
#[test]
fn pdf_fica_pesquisavel_no_lugar_certo() {
    let p = pasta("pesquisavel");
    // Onde "sondagem" está numa folha reta, medido no PDF de onde a imagem saiu
    folha(&p, "Reta", 0.0, 0);
    let centro = |f: &Path| {
        let d = abrir(f).unwrap();
        let (w, h) = tamanhos(&d).unwrap()[0];
        let r = buscar(&d, "sondagem", &mut |_, _| true).unwrap();
        assert_eq!(r.len(), 1, "{}", f.display());
        let q = r[0].faixas[0];
        ((q[0] + q[6]) / 2.0 / w, (q[1] + q[7]) / 2.0 / h)
    };
    let (x, y) = centro(&p.join("Reta base.pdf"));
    for (nome, quartos, giro, (ex, ey)) in
        [("Reta", 0, 0, (x, y)), ("Deitada", 1, 0, (1.0 - y, x)), ("Virada", 2, 0, (1.0 - x, 1.0 - y)), ("Girada", 0, 90, (1.0 - y, x))]
    {
        let mut f = um(&folha(&p, nome, 0.0, quartos), "pdf");
        if giro != 0 {
            f = organizar(&f, &[0], &[(0, giro)], &p.join("Girada no PDF.pdf")).unwrap();
        }
        let (s, feito) = pdf_com_texto(&f, &p.join(format!("{nome} com texto.pdf")), &motores(), &mut |_, _| true).unwrap();
        assert_eq!((feito.lidas, feito.sem_texto), (vec![0], 1), "{nome}");
        let s = s.unwrap();
        assert!(texto_de(&s).contains("fundação será executada"), "{nome}: {}", texto_de(&s));
        let (cx, cy) = centro(&s);
        assert!((cx - ex).abs() < 0.02 && (cy - ey).abs() < 0.02, "{nome}: {cx} {cy}, esperado {ex} {ey}");
        // A imagem não muda
        let (a, b) = (desenhar(&abrir(&f).unwrap(), 0, 1.0).unwrap(), desenhar(&abrir(&s).unwrap(), 0, 1.0).unwrap());
        assert!(a.rgb == b.rgb, "{nome}: a página mudou de aparência");
        // Já tem texto: não faz de novo
        let (nada, feito) = pdf_com_texto(&s, &p.join("x.pdf"), &motores(), &mut |_, _| true).unwrap();
        assert_eq!((nada, feito.sem_texto), (None, 0), "{nome}");
    }
}

#[test]
fn so_pagina_sem_texto_passa_pelo_reconhecimento() {
    let p = pasta("precisa");
    let d = nucleo::extrair::abrir(&pdf(p.join("a.pdf"), 1, "Memorial")).unwrap();
    let ps = nucleo::extrair::paginas(&d, true, &mut |_, _| true).unwrap();
    assert!(!precisa(&ps[0]));
    assert!(precisa(&Default::default()));
}
