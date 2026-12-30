// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Yago Roberto Reis Costa
//! Usa o programa pronto como uma pessoa usaria: clica, digita, salva e confere os arquivos. Guarda fotos da janela na pasta de
//! `DOCUMENTOS_FOTOS`.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, Instant};

use fltk::{app, draw, enums::Key, prelude::*};
use nucleo::editor::{Campo, Editor};
use nucleo::ferramentas::por_senha;
use nucleo::pdf::{abrir, desenhar, html_para_pdf, texto};
use nucleo::{Erro, ocr::Ocr};

use crate::aba::{Aba, Fase, Ferramenta};
use crate::janela::{Acao, App, Evento, Lugar, executar, volta};
use crate::tela::R;
use guardado::{Pastas, entregar, ler_recentes};

type Eu = Rc<RefCell<App>>;

fn falha<T>(m: impl Into<String>) -> Result<T, Erro> {
    Err(Erro::Falhou(m.into()))
}

struct Prova {
    eu: Eu,
    fotos: Option<PathBuf>,
    numero: usize,
}

impl Prova {
    fn esperar(&self, o_que: &str, pronto: impl Fn(&mut App) -> bool) -> Result<(), Erro> {
        let inicio = Instant::now();
        while inicio.elapsed() < Duration::from_secs(20) {
            volta(&self.eu, 0.01);
            if pronto(&mut self.eu.borrow_mut()) {
                return Ok(());
            }
        }
        let aviso = self.eu.borrow().aviso.as_ref().map(|a| a.0.clone());
        falha(format!("{o_que}: não aconteceu em 20 segundos. Aviso na tela: {aviso:?}"))
    }

    fn descansar(&self) {
        for _ in 0..8 {
            volta(&self.eu, 0.02);
        }
    }

    /// Tira uma foto da janela e devolve os pontos dela.
    fn foto(&mut self, nome: &str) -> Result<(Vec<u8>, usize, usize), Erro> {
        self.descansar();
        let mut j = self.eu.borrow().janela.clone();
        j.redraw();
        app::flush();
        self.descansar();
        // O desenho da janela acontece dentro da captura: o estado não pode estar emprestado
        let i = draw::capture_window(&mut j).map_err(|e| Erro::Falhou(e.to_string()))?;
        let (w, h) = (i.data_w() as u32, i.data_h() as u32);
        let b = i.to_rgb_data();
        let passo = b.len() / (w * h) as usize;
        let rgb: Vec<u8> = b.chunks_exact(passo).flat_map(|p| [p[0], p[1], p[2]]).collect();
        self.numero += 1;
        if let Some(p) = &self.fotos {
            let i = image::RgbImage::from_raw(w, h, rgb.clone()).ok_or(Erro::Falhou("foto da janela".into()))?;
            i.save(p.join(format!("{:02} {nome}.png", self.numero))).map_err(|e| Erro::Falhou(e.to_string()))?;
        }
        println!("foto {nome}: {w} x {h}");
        Ok((rgb, w as usize, h as usize))
    }

    fn mandar(&self, e: Evento) {
        self.eu.borrow().fila.borrow_mut().push_back(e);
        volta(&self.eu, 0.01);
    }

    fn arrastar(&self, de: (f32, f32), ate: (f32, f32)) {
        self.mandar(Evento::Moveu { x: de.0, y: de.1 });
        self.mandar(Evento::Apertou { x: de.0, y: de.1, botao: 1, cliques: 0 });
        for k in 1..=8 {
            let k = k as f32 / 8.0;
            self.mandar(Evento::Moveu { x: de.0 + (ate.0 - de.0) * k, y: de.1 + (ate.1 - de.1) * k });
        }
        self.mandar(Evento::Soltou { x: ate.0, y: ate.1 });
    }

    fn clicar_em(&self, x: f32, y: f32) {
        self.arrastar((x, y), (x, y));
    }

    /// Clica no botão que faz [acao]; é erro se ele não está na tela ou está coberto.
    fn clicar(&self, acao: &Acao) -> Result<(), Erro> {
        self.descansar();
        let onde = {
            let a = self.eu.borrow();
            a.vivas().iter().rev().find(|x| x.acao == *acao).map(|x| (x.r.cx(), x.r.cy()))
        };
        let Some((x, y)) = onde else { return falha(format!("o botão {acao:?} não está na tela")) };
        let (w, h) = self.eu.borrow().tamanho();
        if x < 0.0 || y < 0.0 || x > w || y > h {
            return falha(format!("o botão {acao:?} está fora da janela, em {x} x {y}"));
        }
        self.clicar_em(x, y);
        Ok(())
    }

    fn escrever(&self, t: &str) -> Result<(), Erro> {
        self.esperar("o campo de digitar", |a| a.campo.visible())?;
        self.eu.borrow_mut().campo.set_value(t);
        self.mandar(Evento::Digitou);
        Ok(())
    }

    fn teclar(&self, c: char, ctrl: bool, shift: bool) {
        self.mandar(Evento::Tecla { tecla: Key::from_char(c), ctrl, shift });
    }

    fn abrir(&self, p: &Path) {
        self.eu.borrow_mut().abrir(p);
    }

    fn pronta(&self) -> Result<(), Erro> {
        self.esperar("abrir o documento", |a| a.aba().is_some_and(|a| a.fase == Fase::Pronta && !a.folhas.is_empty() && a.conteudos.contains_key(&0)))
    }

    /// Onde a primeira página está na tela.
    fn pagina(&self) -> Result<R, Erro> {
        let mut a = self.eu.borrow_mut();
        let (v, duas) = (a.vista(), a.pref.duas);
        a.aba().and_then(|a| a.visiveis(&v, duas).first().map(|q| q.1)).ok_or(Erro::Falhou("nenhuma página na tela".into()))
    }

    /// O lugar na tela do texto [t] da primeira página.
    fn achar(&self, t: &str) -> Result<R, Erro> {
        let q = self.pagina()?;
        let mut a = self.eu.borrow_mut();
        let a = a.aba().ok_or(Erro::Falhou("nenhum documento".into()))?;
        let c = &a.conteudos.get(&0).ok_or(Erro::Falhou("página sem texto".into()))?.texto;
        let f = c.buscar(t).first().and_then(|x| c.faixas(x.clone()).first().copied()).ok_or(Erro::Falhou(format!("{t} não está na página")))?;
        Ok(a.na_tela(&q, crate::tela::r(f[0], f[1], f[6] - f[0], f[7] - f[1])))
    }

    fn mudou(&self, o_que: &str, antes: u64) -> Result<(), Erro> {
        self.esperar(o_que, |a| a.aba().is_some_and(|a| a.situacao.versao > antes && a.conteudos.get(&0).is_some_and(|c| c.versao == a.situacao.versao)))
    }

    fn da_aba<T>(&self, f: impl FnOnce(&mut Aba) -> T) -> Result<T, Erro> {
        self.eu.borrow_mut().aba().map(f).ok_or(Erro::Falhou("nenhum documento aberto".into()))
    }

    fn versao(&self) -> u64 {
        self.da_aba(|a| a.situacao.versao).unwrap_or(0)
    }
}

fn anotacoes(p: &Path) -> Result<usize, Erro> {
    let b = std::fs::read(p)?;
    Ok(nucleo::mupdf::pdf::PdfDocument::from_copied_bytes(&b)?.load_pdf_page(0)?.annotations().count())
}

/// Um campo de texto, uma caixa de marcar e uma lista.
const FORMULARIO: &str = "%PDF-1.7
1 0 obj <</Type/Catalog/Pages 2 0 R/AcroForm<</Fields[5 0 R 6 0 R 7 0 R]/DA(/Helv 12 Tf 0 g)/DR<</Font<</Helv 4 0 R>>>>>>>> endobj
2 0 obj <</Type/Pages/Kids[3 0 R]/Count 1>> endobj
3 0 obj <</Type/Page/Parent 2 0 R/MediaBox[0 0 400 300]/Resources<</Font<</Helv 4 0 R>>>>/Annots[5 0 R 6 0 R 7 0 R]>> endobj
4 0 obj <</Type/Font/Subtype/Type1/BaseFont/Helvetica/Encoding/WinAnsiEncoding>> endobj
5 0 obj <</Type/Annot/Subtype/Widget/FT/Tx/T(nome)/Rect[50 230 300 252]/F 4/DA(/Helv 12 Tf 0 g)/MK<</BC[0]>>/P 3 0 R>> endobj
6 0 obj <</Type/Annot/Subtype/Widget/FT/Btn/T(ok)/Rect[50 182 66 198]/F 4/AS/Off/MK<</BC[0]/CA(4)>>/P 3 0 R\
/AP<</N<</Sim 8 0 R/Off 9 0 R>>>>>> endobj
7 0 obj <</Type/Annot/Subtype/Widget/FT/Ch/Ff 131072/T(bloco)/Opt[(Bloco A)(Bloco B)(Bloco C)]/V(Bloco A)/Rect[50 140 200 162]\
/F 4/DA(/Helv 12 Tf 0 g)/MK<</BC[0]>>/P 3 0 R>> endobj
8 0 obj <</Type/XObject/Subtype/Form/BBox[0 0 16 16]/Length 24>> stream
0 0 0 rg 3 3 10 10 re f
endstream endobj
9 0 obj <</Type/XObject/Subtype/Form/BBox[0 0 16 16]/Length 0>> stream

endstream endobj
trailer <</Root 1 0 R/Size 10>>
%%EOF
";

fn exemplos(pasta: &Path) -> Result<(), Erro> {
    let linhas: String = (1..=14).map(|k| format!("<tr><td>{k},00</td><td>{}</td><td>Argila arenosa</td></tr>", 1 + 2 * k)).collect();
    let folhas: String = (1..=4)
        .map(|k| {
            let quebra = if k < 4 { " style='page-break-after:always'" } else { "" };
            format!(
                "<div{quebra}><h2>Boletim de sondagem SP-0{k}</h2><p>Cliente: Construtora Exemplo Ltda.</p>\
                 <p>Concreto armado: fck 30 MPa, cobrimento 3 cm.</p><table>{linhas}</table></div>"
            )
        })
        .collect();
    html_para_pdf(&format!("<html><body>{folhas}</body></html>"), &pasta.join("Sondagem SPT.pdf"), false)?;
    por_senha(&pasta.join("Sondagem SPT.pdf"), "obra", &pasta.join("Com senha.pdf"))?;
    std::fs::write(pasta.join("Notas da obra.md"), "# Notas da obra\n\n- Concretagem na **sexta**\n- Conferir a armadura\n\n| Peça | Aço |\n|---|---|\n| P1 | 10 mm |\n")?;
    std::fs::write(pasta.join("Armaduras.csv"), "Peça;Aço;Quantidade\nP1;10 mm;24\nV2;8 mm;36\n")?;
    let log: String = (1..=300).map(|k| format!("{k:03} leitura do sensor, situação {}\n", if k == 250 { "ALERTA" } else { "normal" })).collect();
    std::fs::write(pasta.join("Leituras.log"), log)?;
    std::fs::write(pasta.join("Memorial.docx"), b"PK\x03\x04")?;
    std::fs::write(pasta.join("Quebrado.pdf"), b"%PDF-1.7\nnada aqui")?;
    let prancha = "<svg xmlns='http://www.w3.org/2000/svg' width='3370' height='2384'><rect x='40' y='40' width='3290' height='2304' fill='none' stroke='black' \
                   stroke-width='4'/><path d='M200 200L3000 2100M200 2100L3000 200' stroke='black'/><text x='1600' y='1200' font-size='40'>Prancha A0</text></svg>";
    std::fs::write(pasta.join("Prancha.svg"), prancha)?;
    std::fs::write(pasta.join("Formulário.pdf"), FORMULARIO)?;
    Ok(())
}

pub fn rodar() -> Result<(), Erro> {
    let base = std::env::temp_dir().join(format!("Prova ção {}", std::process::id()));
    let docs = base.join("Obras/Galpão 2");
    std::fs::create_dir_all(&docs)?;
    let r = provar(&base, &docs);
    let _ = std::fs::remove_dir_all(&base);
    r?;
    reconhecer()
}

fn provar(base: &Path, docs: &Path) -> Result<(), Erro> {
    exemplos(docs)?;
    let pastas = Pastas::em(base);
    let _a = app::App::default();
    let eu = App::novo(pastas.clone());
    eu.borrow_mut().escuro = Some(false);
    eu.borrow_mut().mostrar();
    let janela = eu.borrow().janela.clone();
    janela.wait_for_expose();
    let fotos = std::env::var_os("DOCUMENTOS_FOTOS").map(PathBuf::from);
    if let Some(p) = &fotos {
        std::fs::create_dir_all(p)?;
    }
    let mut p = Prova { eu, fotos, numero: 0 };
    p.foto("sem recentes")?;
    let pdf = docs.join("Sondagem SPT.pdf");

    // Leitor
    p.abrir(&pdf);
    p.pronta()?;
    let (b, w, h) = p.foto("leitor")?;
    let escuros = b.chunks(3).filter(|c| c[0] < 100).count();
    if escuros < 100 {
        return falha(format!("a página não apareceu: só {escuros} pontos escuros em {w} x {h}"));
    }
    p.esperar("as miniaturas", |a| a.aba().is_some_and(|a| a.minis.len() == 4))?;
    p.clicar(&Acao::Pagina(2))?;
    let atual = |a: &mut App| {
        let (v, d) = (a.vista(), a.pref.duas);
        a.aba().map(|a| a.atual(&v, d))
    };
    p.esperar("ir para a página 3", |a| atual(a) == Some(2))?;
    p.clicar(&Acao::Pagina(0))?;

    // Seleção de texto: arrastando e com dois cliques
    let q = p.achar("Construtora Exemplo")?;
    p.arrastar((q.x + 1.0, q.cy()), (q.dir() - 1.0, q.cy()));
    let s = p.da_aba(|a| a.texto_selecionado())?;
    if s.as_deref() != Some("Construtora Exemplo") {
        return falha(format!("a seleção pegou {s:?}"));
    }
    p.foto("seleção")?;
    p.mandar(Evento::Apertou { x: q.x + 5.0, y: q.cy(), botao: 1, cliques: 1 });
    p.mandar(Evento::Soltou { x: q.x + 5.0, y: q.cy() });
    let s = p.da_aba(|a| a.texto_selecionado())?;
    if s.as_deref() != Some("Construtora") {
        return falha(format!("dois cliques pegaram {s:?}"));
    }

    // Busca
    p.clicar(&Acao::Buscar)?;
    p.escrever("concreto")?;
    p.esperar("a busca", |a| a.aba().is_some_and(|a| a.busca.acertos.len() == 4 && !a.busca.andando))?;
    p.clicar(&Acao::Proximo(1))?;
    p.esperar("o próximo achado", |a| atual(a) == Some(1))?;
    p.foto("busca")?;
    p.clicar(&Acao::FecharBusca)?;
    executar(&p.eu, Acao::Pagina(0));

    // Editor
    p.clicar(&Acao::Usar(Ferramenta::Marcar))?;
    let q = p.achar("Concreto armado: fck 30 MPa")?;
    let v = p.versao();
    p.arrastar((q.x + 1.0, q.cy()), (q.dir() - 1.0, q.cy()));
    p.mudou("marcar o texto", v)?;
    p.foto("marcar")?;
    p.clicar(&Acao::Usar(Ferramenta::Caneta))?;
    p.clicar(&Acao::PorCor(3))?;
    let (q, v) = (p.pagina()?, p.versao());
    p.arrastar((q.x + q.w * 0.6, q.y + 120.0), (q.x + q.w * 0.8, q.y + 160.0));
    p.mudou("desenhar", v)?;
    p.clicar(&Acao::Usar(Ferramenta::Texto))?;
    p.clicar_em(q.x + q.w * 0.55, q.y + 200.0);
    p.escrever("Vistoria: ação")?;
    p.foto("escrever")?;
    let v = p.versao();
    p.mandar(Evento::Terminou(true));
    p.mudou("escrever", v)?;
    p.clicar(&Acao::Assinar)?;
    p.descansar();
    let papel = p.eu.borrow().areas.iter().find(|a| a.dica == "papel").map(|a| a.r).ok_or(Erro::Falhou("o papel da assinatura não abriu".into()))?;
    p.arrastar((papel.x + 80.0, papel.y + 120.0), (papel.x + 220.0, papel.y + 50.0));
    p.arrastar((papel.x + 220.0, papel.y + 50.0), (papel.x + 400.0, papel.y + 130.0));
    p.foto("assinatura")?;
    p.clicar(&Acao::AssinaturaDesenhada)?;
    p.esperar("a assinatura na página", |a| a.aba().is_some_and(|a| a.posta.is_some()))?;
    p.foto("assinatura solta")?;
    let v = p.versao();
    p.clicar(&Acao::FixarAssinatura)?;
    p.mudou("fixar a assinatura", v)?;
    let v = p.versao();
    p.clicar(&Acao::Desfazer)?;
    p.mudou("desfazer", v)?;
    let v = p.versao();
    p.clicar(&Acao::Refazer)?;
    p.mudou("refazer", v)?;
    p.foto("editado")?;
    if anotacoes(&pdf)? != 0 {
        return falha("o arquivo mudou antes de salvar");
    }
    p.clicar(&Acao::Salvar)?;
    p.esperar("salvar", |a| a.aba().is_some_and(|a| !a.situacao.alterado))?;
    let n = anotacoes(&pdf)?;
    if n != 4 {
        return falha(format!("o arquivo salvo tem {n} anotações, e não 4"));
    }

    // Apagar uma anotação e a pergunta ao fechar
    let q = p.achar("Concreto armado: fck 30 MPa")?;
    p.clicar_em(q.cx(), q.cy());
    p.esperar("tocar na marcação", |a| a.aba().is_some_and(|a| a.anotacao.is_some()))?;
    p.foto("anotação tocada")?;
    let v = p.versao();
    p.clicar(&Acao::ApagarAnotacao)?;
    p.mudou("apagar", v)?;
    let id = p.da_aba(|a| a.id)?;
    p.clicar(&Acao::FecharAba(id))?;
    p.esperar("a pergunta ao fechar", |a| a.dialogo.is_some())?;
    p.foto("fechar com mudanças")?;
    p.clicar(&Acao::Voltar)?;
    p.clicar(&Acao::Desfazer)?;
    p.esperar("voltar ao que está salvo", |a| a.aba().is_some_and(|a| !a.situacao.alterado))?;

    // Tarja, com o tema escuro
    p.eu.borrow_mut().escuro = Some(true);
    p.clicar(&Acao::Usar(Ferramenta::Tarjar))?;
    let q = p.achar("Construtora Exemplo Ltda.")?;
    p.arrastar((q.x - 1.0, q.y - 1.0), (q.dir() + 1.0, q.pe() + 1.0));
    p.foto("tarjar")?;
    p.clicar(&Acao::Tarjar)?;
    let novo = docs.join("Sondagem SPT - tarjado.pdf");
    p.esperar("o arquivo tarjado", |a| a.aba().is_some_and(|a| a.caminho == novo))?;
    p.pronta()?;
    p.foto("tarjado")?;
    let t = texto(&abrir(&novo)?)?;
    if t.matches("Construtora").count() != 3 || texto(&abrir(&pdf)?)?.matches("Construtora").count() != 4 {
        return falha("a tarja não apagou o texto, ou mudou o original");
    }
    p.eu.borrow_mut().escuro = Some(false);

    // Senha errada e certa
    p.abrir(&docs.join("Com senha.pdf"));
    p.escrever("errada")?;
    p.mandar(Evento::Terminou(true));
    p.esperar("recusar a senha", |a| a.aba().is_some_and(|a| a.fase == Fase::Senha { errada: true }))?;
    p.escrever("obra")?;
    p.foto("senha")?;
    p.clicar(&Acao::Confirmar)?;
    p.pronta()?;

    // Formulário
    p.abrir(&docs.join("Formulário.pdf"));
    p.pronta()?;
    let tocar = |p: &Prova, x: f32, y: f32| -> Result<(), Erro> {
        let q = p.pagina()?;
        let t = p.da_aba(|a| a.na_tela(&q, crate::tela::r(x, y, 0.0, 0.0)))?;
        p.clicar_em(t.x, t.y);
        Ok(())
    };
    tocar(&p, 100.0, 60.0)?;
    p.escrever("Maria da Conceição")?;
    p.foto("formulário")?;
    let v = p.versao();
    p.mandar(Evento::Terminou(true));
    p.mudou("preencher o campo", v)?;
    let v = p.versao();
    tocar(&p, 60.0, 110.0)?;
    p.mudou("marcar a caixa", v)?;
    tocar(&p, 100.0, 150.0)?;
    p.esperar("a lista do campo", |a| a.lista.is_some())?;
    let v = p.versao();
    let opcao = p.eu.borrow().lista.as_ref().and_then(|l| l.itens.get(1).map(|i| i.2.clone()));
    p.clicar(&opcao.ok_or(Erro::Falhou("a lista do campo veio vazia".into()))?)?;
    p.mudou("escolher na lista", v)?;
    p.foto("formulário preenchido")?;

    // Outro programa mudou o arquivo aberto
    let mut b = std::fs::read(docs.join("Formulário.pdf"))?;
    b.extend(b"\n%mudou\n");
    std::fs::write(docs.join("Formulário.pdf"), b)?;
    p.teclar('s', true, false);
    p.esperar("avisar que o arquivo mudou", |a| a.dialogo.is_some())?;
    p.foto("arquivo mudado por fora")?;
    p.clicar(&Acao::SalvarPorCima)?;
    p.esperar("salvar por cima", |a| a.aba().is_some_and(|a| !a.situacao.alterado))?;
    let mut e = Editor::abrir(&docs.join("Formulário.pdf"), "")?;
    let nome = matches!(e.tocar_campo(0, 100.0, 60.0)?, Some(Campo::Texto { valor, .. }) if valor == "Maria da Conceição");
    let bloco = matches!(e.tocar_campo(0, 100.0, 150.0)?, Some(Campo::Escolha { valor, .. }) if valor == "Bloco B");
    if !nome || !bloco {
        return falha(format!("o formulário salvo não tem o que foi preenchido: nome {nome}, bloco {bloco}"));
    }

    // Atalhos
    let aberta = |p: &Prova| p.eu.borrow().lugar;
    let antes = aberta(&p);
    p.mandar(Evento::Tecla { tecla: Key::Tab, ctrl: true, shift: false });
    if aberta(&p) == antes {
        return falha("Ctrl+Tab não trocou de aba");
    }
    p.mandar(Evento::Tecla { tecla: Key::Tab, ctrl: true, shift: true });
    p.teclar('w', true, false);
    if p.eu.borrow().abas.iter().any(|a| Lugar::Documento(a.id) == antes) {
        return falha("Ctrl+W não fechou a aba");
    }
    p.abrir(&pdf);
    p.pronta()?;
    p.mandar(Evento::Tecla { tecla: Key::End, ctrl: false, shift: false });
    p.esperar("ir ao fim", |a| atual(a) == Some(3))?;
    p.teclar('g', true, false);
    p.escrever("2")?;
    p.foto("ir para página")?;
    p.mandar(Evento::Terminou(true));
    p.esperar("ir para a página 2", |a| atual(a) == Some(1))?;
    p.mandar(Evento::Tecla { tecla: Key::Home, ctrl: false, shift: false });
    executar(&p.eu, Acao::Painel('s'));
    p.foto("sumário")?;
    executar(&p.eu, Acao::Painel('m'));

    // Outras exibições
    p.abrir(&docs.join("Com senha.pdf"));
    executar(&p.eu, Acao::Duas);
    executar(&p.eu, Acao::Noturno);
    p.esperar("o modo noturno", |a| a.aba().is_some_and(|a| a.folhas.len() >= 2))?;
    p.foto("duas páginas à noite")?;
    executar(&p.eu, Acao::Duas);
    executar(&p.eu, Acao::Noturno);
    p.clicar(&Acao::Mais)?;
    p.foto("mais opções")?;
    executar(&p.eu, Acao::Voltar);
    p.abrir(&docs.join("Prancha.svg"));
    p.pronta()?;
    p.foto("prancha")?;
    for _ in 0..12 {
        executar(&p.eu, Acao::Zoom(1.25));
    }
    p.eu.borrow_mut().aba().into_iter().for_each(|a| a.rolagem = (0.0, 0.0));
    let (v, duas) = (p.eu.borrow().vista(), false);
    p.da_aba(|a| a.mostrar(0, 1700.0, 1190.0, &v, duas))?;
    p.esperar("o detalhe da prancha", |a| a.aba().is_some_and(|a| a.detalhe.is_some()))?;
    p.foto("prancha de perto")?;

    // Os outros leitores
    for (n, foto) in [("Notas da obra.md", "markdown"), ("Armaduras.csv", "tabela")] {
        p.abrir(&docs.join(n));
        p.pronta()?;
        p.foto(foto)?;
    }
    p.abrir(&docs.join("Leituras.log"));
    p.clicar(&Acao::Buscar)?;
    p.escrever("alerta")?;
    p.foto("texto")?;
    if p.da_aba(|a| a.busca.atual)? != 1 {
        return falha("a busca não achou a palavra no texto");
    }
    executar(&p.eu, Acao::Voltar);
    p.abrir(&docs.join("Memorial.docx"));
    p.esperar("o aviso do Office", |a| a.aba().is_some_and(|a| a.fase == Fase::Externo))?;
    p.foto("arquivo do Office")?;
    p.abrir(&docs.join("Quebrado.pdf"));
    p.esperar("o erro do arquivo quebrado", |a| a.aba().is_some_and(|a| matches!(a.fase, Fase::Erro(_))))?;

    // Recentes, janela única e fim
    p.clicar(&Acao::Ir(Lugar::Recentes))?;
    p.esperar("o tamanho dos recentes", |a| a.tamanhos.len() >= 6)?;
    p.foto("recentes")?;
    p.clicar(&Acao::Filtro(Some("pdf".into())))?;
    p.eu.borrow_mut().escuro = Some(true);
    p.foto("recentes à noite")?;
    p.eu.borrow_mut().escuro = Some(false);
    let n = p.eu.borrow().abas.len();
    p.clicar(&Acao::Abrir(pdf.clone()))?;
    if p.eu.borrow().abas.len() != n {
        return falha("o mesmo arquivo abriu duas abas");
    }
    p.clicar(&Acao::Ir(Lugar::Sobre))?;
    p.foto("sobre")?;
    let unica = guardado::Janela::unica(&pastas)?.ok_or(Erro::Falhou("a janela única já tinha dono".into()))?;
    entregar(&pastas, std::slice::from_ref(&pdf))?;
    if unica.receber() != Some(vec![pdf]) {
        return falha("o pedido de abrir não chegou à janela");
    }
    executar(&p.eu, Acao::Sair);
    if !p.eu.borrow().acabou || ler_recentes(&pastas).len() < 6 {
        return falha("o programa não terminou direito");
    }
    Ok(())
}

/// Confere o reconhecimento de texto com os motores que vêm ao lado do executável.
fn reconhecer() -> Result<(), Erro> {
    let arquivo = std::env::temp_dir().join(format!("Prova ção {}.pdf", std::process::id()));
    html_para_pdf("<html><body><h1>Documentos</h1><p>Prova dos motores no Windows</p></body></html>", &arquivo, false)?;
    let motores = std::env::current_exe()?.with_file_name("motores");
    let lib = motores.join(if cfg!(windows) { "onnxruntime.dll" } else { "libonnxruntime.so" });
    let mut ocr = Ocr::novo(&lib, &motores.join("deteccao.onnx"), &motores.join("leitura.onnx"))?;
    let lido = ocr.ler(&desenhar(&abrir(&arquivo)?, 0, 2.5)?, &mut || true)?;
    let _ = std::fs::remove_file(&arquivo);
    let textos: Vec<String> = lido.linhas.iter().map(|l| l.texto()).collect();
    println!("texto reconhecido: {textos:?}");
    if textos.iter().any(|t| t == "Prova dos motores no Windows") { Ok(()) } else { falha("o texto da página não foi reconhecido") }
}
