// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Yago Roberto Reis Costa
//! Usa o programa pronto como uma pessoa usaria: clica, digita, salva e confere os arquivos. Guarda fotos da janela na pasta de
//! `DOCUMENTOS_FOTOS`.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, Instant};

use fltk::{app, draw, enums::Key, prelude::*};
use nucleo::comentarios::{Especie, Forma};
use nucleo::editor::{Campo, Editor};
use nucleo::ferramentas::por_senha;
use nucleo::medidas::Tipo;
use nucleo::pdf::{abrir, desenhar, html_para_pdf, texto};
use nucleo::{Erro, ocr::Ocr};

use crate::aba::{Aba, Fase, Ferramenta};
use crate::bancada::{Estado, Ficha, Mudar, Qual};
use crate::comentar::Comentar;
use crate::folhas::Folha;
use crate::medir::Medir;
use crate::comparacao::Comparar;
use crate::janela::{DESTINO, Acao, App, Evento, Grupo, Lugar, Uso, executar, volta};
use crate::motor::Pedido;
use crate::tela::R;
use crate::win::Botao;
use guardado::{Escolha, Pastas, entregar, ler_preferencias, ler_recentes};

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

    /// Numa tela que rola inteira, vai do começo ao fim até [ver] achar.
    fn procurar(&self, ver: &dyn Fn() -> Option<(f32, f32)>) {
        self.descansar();
        if ver().is_some() || !self.eu.borrow().rola() {
            return;
        }
        let (w, h) = self.eu.borrow().tamanho();
        let (x, y) = (w - 60.0, h / 2.0);
        self.mandar(Evento::Roda { x, y, dx: 0.0, dy: -100.0 });
        for _ in 0..40 {
            self.descansar();
            if ver().is_some() {
                return;
            }
            self.mandar(Evento::Roda { x, y, dx: 0.0, dy: 2.0 });
        }
    }

    /// Clica no botão que faz [acao]; é erro se ele não está na tela ou está coberto.
    fn clicar(&self, acao: &Acao) -> Result<(), Erro> {
        let ver = || {
            let a = self.eu.borrow();
            let h = a.tamanho().1;
            a.vivas().iter().rev().find(|x| x.acao == *acao && x.r.h > 12.0).map(|x| (x.r.cx(), x.r.cy())).filter(|p| !a.rola() || p.1 < h)
        };
        self.procurar(&ver);
        let mut onde = ver();
        if onde.is_none() && matches!(self.eu.borrow().lugar, Lugar::Bancada(_)) {
            // Nas opções que não cabem na janela, rola do começo ao fim até achar
            let x = self.eu.borrow().coluna_das_opcoes().0 + 20.0;
            self.mandar(Evento::Roda { x, y: 250.0, dx: 0.0, dy: -100.0 });
            for _ in 0..40 {
                self.descansar();
                onde = ver();
                let fim = self.eu.borrow_mut().bancada().is_none_or(|b| b.rolagem_opcoes >= b.maximo.1);
                if onde.is_some() || fim {
                    break;
                }
                self.mandar(Evento::Roda { x, y: 250.0, dx: 0.0, dy: 1.0 });
            }
        }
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

    /// Solta arquivos na janela, em cima do que faz [acao] ou no meio dela.
    fn soltar(&self, l: &[PathBuf], acao: Option<&Acao>) -> Result<(), Erro> {
        self.descansar();
        let (w, h) = self.eu.borrow().tamanho();
        let (x, y) = match acao {
            Some(q) => {
                let ver = || self.eu.borrow().vivas().iter().find(|a| a.acao == *q).map(|a| (a.r.cx(), a.r.cy())).filter(|p| p.1 < h);
                self.procurar(&ver);
                ver().ok_or(Erro::Falhou(format!("{q:?} não está na tela")))?
            }
            None => (w / 2.0, h / 2.0),
        };
        self.mandar(Evento::Moveu { x, y });
        self.mandar(Evento::Largaram(l.iter().map(|p| p.to_string_lossy().into_owned()).collect::<Vec<_>>().join("\n")));
        Ok(())
    }

    /// Preenche um campo das opções.
    fn ficha(&self, f: Ficha, t: &str) -> Result<(), Erro> {
        self.clicar(&Acao::Digitar(Uso::Ficha(f)))?;
        self.escrever(t)?;
        self.mandar(Evento::Terminou(true));
        Ok(())
    }

    /// Clica no botão principal, espera acabar e devolve os arquivos gerados.
    fn fazer(&self) -> Result<Vec<PathBuf>, Erro> {
        self.clicar(&Acao::Comecar)?;
        self.esperar("terminar o trabalho", |a| a.tarefa.is_none())?;
        let mut a = self.eu.borrow_mut();
        let b = a.bancada().ok_or(Erro::Falhou("nenhuma ferramenta na tela".into()))?;
        let l = b.gerados();
        println!("{}: {:?}", b.qual.titulo(), b.resumo());
        match l.iter().find(|p| !p.exists()) {
            Some(p) => falha(format!("{} não foi criado", p.display())),
            None => Ok(l),
        }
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

    /// Muda o tamanho de dentro da janela, em pontos de tela a 100%.
    fn redimensionar(&self, w: f32, h: f32) {
        let (mut j, w, h, moldura) = {
            let a = self.eu.borrow();
            (a.janela.clone(), a.tela.p(w), a.tela.p(h), a.moldura)
        };
        if moldura { crate::win::tamanho(j.raw_handle() as _, w, h) } else { j.set_size(w, h) }
        self.descansar();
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
    // A captura não enxerga a transparência; o Mica é fotografado à parte, na tela
    eu.borrow_mut().pref.mica = Some(false);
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
    {
        // O Mica aparece na barra de título e na de comandos, e nunca atrás das páginas
        let a = p.eu.borrow();
        let l = a.opacas();
        let opaco = |x: f32, y: f32| {
            let (x, y) = (a.tela.p(x), a.tela.p(y));
            l.iter().any(|c| x >= c[0] && x < c[0] + c[2] && y >= c[1] && y < c[1] + c[3])
        };
        let v = a.vista();
        if opaco(100.0, 20.0) || opaco(100.0, 60.0) || !opaco(v.cx(), v.cy()) {
            return falha("o Mica não aparece onde devia");
        }
    }
    let escuros = b.chunks(3).filter(|c| c[0] < 100).count();
    if escuros < 100 {
        return falha(format!("a página não apareceu: só {escuros} pontos escuros em {w} x {h}"));
    }
    p.esperar("as miniaturas", |a| a.aba().is_some_and(|a| a.minis.len() == 4))?;
    p.clicar(&Acao::Folha(Folha::Escolher(2)))?;
    let atual = |a: &mut App| {
        let (v, d) = (a.vista(), a.pref.duas);
        a.aba().map(|a| a.atual(&v, d))
    };
    p.esperar("ir para a página 3", |a| atual(a) == Some(2))?;
    p.clicar(&Acao::Folha(Folha::Escolher(0)))?;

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

    // Arrastar o controle de zoom até o meio do trilho
    let k = p.eu.borrow().trilho.ok_or(Erro::Falhou("o controle de zoom não está na tela".into()))?;
    p.arrastar((k.x + 5.0, k.cy()), (k.dir() - 5.0, k.cy()));
    if p.da_aba(|a| a.zoom)? < 3.0 {
        return falha("o controle de zoom não ampliou a página");
    }
    p.arrastar((k.dir() - 5.0, k.cy()), (k.cx() + 1.0, k.cy()));
    if p.da_aba(|a| a.zoom)? != 1.0 {
        return falha("o meio do controle de zoom não é 100%");
    }
    executar(&p.eu, Acao::Ajustar { inteira: false });

    // Editor. A linha de opções não pode mexer na página que está sendo lida
    p.mandar(Evento::Roda { x: 600.0, y: 400.0, dx: 0.0, dy: 2.0 });
    p.descansar();
    let antes = p.pagina()?.y;
    p.clicar(&Acao::Grupo(Grupo::Comentar))?;
    p.descansar();
    let com = p.pagina()?.y;
    p.clicar(&Acao::Grupo(Grupo::Comentar))?;
    p.descansar();
    let depois = p.pagina()?.y;
    if (antes - com).abs() > 0.6 || (antes - depois).abs() > 0.6 {
        return falha(format!("a página andou ao esconder os comandos: {antes}, {com} e {depois}"));
    }
    executar(&p.eu, Acao::Pagina(0));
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
    p.clicar(&Acao::Grupo(Grupo::Assinar))?;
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
    p.clicar(&Acao::Grupo(Grupo::Proteger))?;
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

    folhas(&mut p, docs)?;
    comentar(&mut p, docs)?;
    medir(&mut p, docs)?;
    larguras(&mut p)?;
    ferramentas(&mut p, docs)?;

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
    configuracoes(&mut p, &pastas)?;
    moldura(&mut p)?;
    if crate::win::no_abrir_com() == Some((false, false)) {
        p.clicar(&Acao::AbrirCom(true))?;
        if crate::win::no_abrir_com() != Some((true, true)) {
            return falha("o programa não entrou no \"Abrir com\"");
        }
        p.clicar(&Acao::AbrirCom(false))?;
        if crate::win::no_abrir_com() != Some((false, false)) {
            return falha("o programa não saiu do \"Abrir com\"");
        }
    }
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

/// Os números das páginas do documento da frente, lidos do título "Boletim de sondagem SP-0…". Zero não tem título.
fn numeros(p: &Path) -> Result<Vec<u32>, Erro> {
    let d = abrir(p)?;
    (0..d.page_count()?)
        .map(|i| {
            let t = nucleo::pdf::letras(&d, i)?.texto(0..usize::MAX);
            Ok(t.split_once("SP-0").and_then(|x| x.1.chars().next()?.to_digit(10)).unwrap_or(0))
        })
        .collect()
}

/// O grupo Páginas: escolher, copiar, mover, inserir, numerar e cortar, e tudo de volta com Ctrl+Z.
fn folhas(p: &mut Prova, docs: &Path) -> Result<(), Erro> {
    let f = docs.join("Folhas.pdf");
    // O original já foi salvo com anotações: este nasce de novo
    let corpo: String = (1..=4).map(|k| format!("<div{}><h2>Boletim de sondagem SP-0{k}</h2><p>Texto</p></div>", if k < 4 { " style='page-break-after:always'" } else { "" })).collect();
    html_para_pdf(&format!("<html><body>{corpo}</body></html>"), &f, false)?;
    p.abrir(&f);
    p.pronta()?;
    p.clicar(&Acao::Grupo(Grupo::Paginas))?;
    let sair = docs.join("Folhas prontas.pdf");
    // Salva numa cópia e lê a ordem das páginas nela
    let ordem = |p: &Prova| -> Result<Vec<u32>, Erro> {
        let _ = std::fs::remove_file(&sair);
        p.descansar();
        p.da_aba(|a| a.pedir(Pedido::Extrair { paginas: (0..a.tamanhos.len()).collect(), destino: sair.clone() }))?;
        p.esperar("a cópia das páginas", |a| sair.exists() && a.aviso.as_ref().is_some_and(|a| a.0.starts_with("Criado")))?;
        p.eu.borrow_mut().aviso = None;
        numeros(&sair)
    };
    let confere = |p: &Prova, o_que: &str, certa: &[u32]| -> Result<(), Erro> {
        let l = ordem(p)?;
        if l == certa { Ok(()) } else { falha(format!("{o_que}: a ordem ficou {l:?}, e não {certa:?}")) }
    };
    let fazer = |p: &Prova, x: Folha| -> Result<(), Erro> {
        let v = p.versao();
        p.clicar(&Acao::Folha(x))?;
        p.esperar(&format!("{x:?}"), |a| a.aba().is_some_and(|a| a.situacao.versao > v))
    };

    p.clicar(&Acao::Folha(Folha::Escolher(1)))?;
    executar(&p.eu, Acao::Folha(Folha::Somar(2)));
    p.foto("páginas escolhidas")?;
    // O botão direito numa escolhida mantém a escolha
    p.descansar();
    let onde = p.eu.borrow().areas.iter().find(|a| a.acao == Acao::Folha(Folha::Escolher(2))).map(|a| (a.r.cx(), a.r.y + 30.0));
    let (x, y) = onde.ok_or(Erro::Falhou("a miniatura da página 3 não está na tela".into()))?;
    p.mandar(Evento::Apertou { x, y, botao: 3, cliques: 0 });
    p.foto("menu das páginas")?;
    p.clicar(&Acao::Folha(Folha::Recortar))?;
    p.esperar("recortar", |a| a.copiadas.is_some())?;
    p.foto("páginas recortadas")?;
    confere(p, "recortar sem colar", &[1, 2, 3, 4])?;
    executar(&p.eu, Acao::Folha(Folha::Escolher(3)));
    let v = p.versao();
    p.teclar('v', true, false);
    p.esperar("colar as recortadas", |a| a.aba().is_some_and(|a| a.situacao.versao > v))?;
    confere(p, "mover", &[1, 4, 2, 3])?;
    if p.da_aba(|a| a.escolhidas.iter().copied().collect::<Vec<_>>())? != [2, 3] {
        return falha("as páginas coladas não ficaram escolhidas");
    }
    fazer(p, Folha::Duplicar)?;
    confere(p, "duplicar", &[1, 4, 2, 3, 2, 3])?;
    let v = p.versao();
    p.mandar(Evento::Tecla { tecla: Key::Delete, ctrl: false, shift: false });
    p.esperar("excluir pelo teclado", |a| a.aba().is_some_and(|a| a.situacao.versao > v))?;
    confere(p, "excluir", &[1, 4, 2, 3])?;
    executar(&p.eu, Acao::Folha(Folha::Escolher(0)));
    fazer(p, Folha::EmBranco)?;
    fazer(p, Folha::Girar(90))?;
    if p.da_aba(|a| a.tamanhos[1].0 > a.tamanhos[1].1)? {
        p.foto("página em branco girada")?;
    } else {
        return falha("a página em branco não girou");
    }
    fazer(p, Folha::Inverter)?;
    confere(p, "inverter", &[3, 2, 4, 0, 1])?;
    let v = p.versao();
    p.eu.borrow_mut().inserir_arquivo(docs.join("Formulário.pdf"));
    p.esperar("inserir de outro arquivo", |a| a.aba().is_some_and(|a| a.situacao.versao > v && a.tamanhos.len() == 6))?;
    for _ in 0..7 {
        let v = p.versao();
        p.clicar(&Acao::Desfazer)?;
        p.esperar("desfazer", |a| a.aba().is_some_and(|a| a.situacao.versao > v))?;
    }
    confere(p, "desfazer tudo", &[1, 2, 3, 4])?;
    if p.da_aba(|a| a.situacao.alterado)? {
        return falha("desfazer tudo não voltou ao que estava salvo");
    }

    // Numerar e cortar mostram na página como ela vai ficar
    p.clicar(&Acao::Usar(Ferramenta::Numerar))?;
    p.clicar(&Acao::Folha(Folha::EscolherCanto))?;
    p.foto("numerar")?;
    p.clicar(&Acao::Folha(Folha::PorCanto(nucleo::folhas::Canto { em_cima: true, lado: 2 })))?;
    p.clicar(&Acao::Folha(Folha::Comeco(1)))?;
    p.foto("numerar em cima")?;
    fazer(p, Folha::Numerar)?;
    p.clicar(&Acao::Usar(Ferramenta::Cortar))?;
    executar(&p.eu, Acao::Pagina(0));
    executar(&p.eu, Acao::Ajustar { inteira: true });
    p.descansar();
    let q = p.pagina()?;
    p.arrastar((q.x + q.w * 0.1, q.y + q.h * 0.02), (q.x + q.w * 0.95, q.y + q.h * 0.6));
    p.foto("cortar")?;
    fazer(p, Folha::Cortar { todas: true })?;
    p.foto("cortado")?;
    let t = p.da_aba(|a| a.tamanhos.clone())?;
    if t.iter().any(|t| (t.0 - 506.0).abs() > 4.0 || (t.1 - 488.0).abs() > 4.0) {
        return falha(format!("o corte deixou as páginas com {t:?}"));
    }
    executar(&p.eu, Acao::Salvar);
    p.esperar("salvar as páginas", |a| a.aba().is_some_and(|a| !a.situacao.alterado))?;
    let s = texto(&abrir(&f)?)?;
    if !s.contains("2 de 5") || !s.contains("5 de 5") {
        return falha("os números não foram para o arquivo");
    }

    p.eu.borrow_mut().grupo = Some(Grupo::Comentar);
    Ok(())
}

/// Uma planta em A3 deitada, com uma sala de 400 por 200 pontos.
fn planta(p: &Path) -> Result<(), Erro> {
    let c = "3 w 200 300 400 200 re S 600 300 300 200 re S 1 w 200 200 m 900 200 l S";
    let s = format!(
        "%PDF-1.7\n1 0 obj<</Type/Catalog/Pages 2 0 R>>endobj\n2 0 obj<</Type/Pages/Kids[3 0 R]/Count 1>>endobj\n\
         3 0 obj<</Type/Page/Parent 2 0 R/MediaBox[0 0 1191 842]/Contents 4 0 R>>endobj\n\
         4 0 obj<</Length {}>>stream\n{c}\nendstream endobj\ntrailer<</Root 1 0 R/Size 5>>\n%%EOF\n",
        c.len()
    );
    Ok(std::fs::write(p, s)?)
}

/// O grupo Medir: a escala, prender nas linhas, a lista, a tabela e desfazer.
fn comentar(p: &mut Prova, docs: &Path) -> Result<(), Erro> {
    let f = docs.join("Contrato de locação.pdf");
    let corpo = "<h1>Contrato de locação</h1><p>A locação vale por trinta meses, contados da entrega das chaves.</p>\
        <p>Ao fim do prazo, o contrato segue por tempo indeterminado.</p><p>O atraso gera multa de dez por cento.</p>";
    html_para_pdf(&format!("<html><body>{corpo}</body></html>"), &f, false)?;
    p.abrir(&f);
    p.esperar("abrir o contrato", |a| a.aba().is_some_and(|a| a.fase == Fase::Pronta && a.conteudos.contains_key(&0)))?;
    if p.eu.borrow().grupo != Some(Grupo::Comentar) {
        p.clicar(&Acao::Grupo(Grupo::Comentar))?;
    }
    executar(&p.eu, Acao::Ajustar { inteira: true });
    p.foto("comentar")?;
    let traca = |p: &Prova, f: Ferramenta, t: &str| -> Result<(), Erro> {
        p.clicar(&Acao::Usar(f))?;
        let (q, v) = (p.achar(t)?, p.versao());
        // Bem na beirada: com a página pequena, um ponto já passa da metade de uma letra fina
        p.arrastar((q.x, q.cy()), (q.dir(), q.cy()));
        p.mudou(t, v)
    };
    traca(p, Ferramenta::Marcar, "Ao fim do prazo, o contrato segue")?;
    traca(p, Ferramenta::Sublinhar, "trinta meses")?;
    traca(p, Ferramenta::Riscar, "dez por cento")?;
    p.clicar(&Acao::Usar(Ferramenta::Nota))?;
    let q = p.pagina()?;
    p.clicar_em(q.x + q.w * 0.85, q.y + q.h * 0.12);
    p.escrever("Confirmar o prazo com o locador antes de assinar")?;
    p.foto("escrevendo a nota")?;
    let v = p.versao();
    p.mandar(Evento::Terminou(true));
    p.mudou("prender a nota", v)?;
    // Uma nota sem texto não fica no documento
    p.clicar_em(q.x + q.w * 0.5, q.y + q.h * 0.8);
    p.mandar(Evento::Terminou(true));
    for (k, (forma, _)) in Forma::TODAS.into_iter().enumerate() {
        p.clicar(&Acao::Comentar(Comentar::EscolherForma))?;
        if k == 0 {
            p.foto("escolher a forma")?;
        }
        p.clicar(&Acao::Usar(Ferramenta::Forma(forma)))?;
        let (x, y, v) = (q.x + q.w * (0.12 + 0.2 * k as f32), q.y + q.h * 0.45, p.versao());
        // Um clique sem arrastar não desenha
        p.clicar_em(x, y);
        p.arrastar((x, y), (x + q.w * 0.15, y + q.h * 0.08));
        p.mudou("desenhar a forma", v)?;
    }
    p.foto("formas")?;
    p.descansar();
    let l = p.da_aba(|a| a.comentarios.clone())?;
    let formas = l.iter().filter(|c| matches!(c.especie, Especie::Forma(_))).count();
    let tem = |e: Especie, t: &str| l.iter().any(|c| c.especie == e && (c.texto == t || c.trecho == t));
    if l.len() != 8
        || formas != 4
        || !tem(Especie::Sublinhado, "trinta meses")
        || !tem(Especie::Riscado, "dez por cento")
        || !tem(Especie::Marcado, "Ao fim do prazo, o contrato segue")
        || !tem(Especie::Nota, "Confirmar o prazo com o locador antes de assinar")
    {
        return falha(format!("a lista de comentários saiu assim: {l:?}"));
    }
    // A lista leva ao comentário, que pode ser trocado
    let n = l.iter().position(|c| c.especie == Especie::Nota).unwrap_or(0);
    let larga = p.eu.borrow().tamanho().0 >= 900.0;
    if larga {
        p.clicar(&Acao::Comentar(Comentar::Lista))?;
        p.clicar(&Acao::Comentar(Comentar::Escolher(n)))?;
        if p.eu.borrow().largura_lateral() == 0.0 {
            return falha("a lista de comentários não abriu");
        }
    } else {
        executar(&p.eu, Acao::Comentar(Comentar::Escolher(n)));
    }
    p.foto("comentário escolhido")?;
    p.clicar(&Acao::Comentar(Comentar::Escrever))?;
    p.escrever("Prazo confirmado")?;
    let v = p.versao();
    p.mandar(Evento::Terminou(true));
    p.mudou("trocar a nota", v)?;
    // Uma marcação também leva comentário, e tocar nela mostra
    let q = p.achar("trinta meses")?;
    p.clicar_em(q.cx(), q.cy());
    p.clicar(&Acao::Comentar(Comentar::Escrever))?;
    p.escrever("São 30 ou 36?")?;
    let v = p.versao();
    p.mandar(Evento::Terminou(true));
    p.mudou("comentar o sublinhado", v)?;
    p.clicar_em(q.cx(), q.cy());
    p.foto("marcação com comentário")?;
    let v = p.versao();
    p.mandar(Evento::Tecla { tecla: Key::Delete, ctrl: false, shift: false });
    p.mudou("excluir o sublinhado", v)?;
    executar(&p.eu, Acao::Salvar);
    p.esperar("salvar os comentários", |a| a.aba().is_some_and(|a| !a.situacao.alterado))?;
    // Aberto de novo, o documento já mostra a lista
    let id = p.da_aba(|a| a.id)?;
    executar(&p.eu, Acao::FecharAba(id));
    p.abrir(&f);
    p.esperar("os comentários do arquivo", |a| a.aba().is_some_and(|a| a.comentarios.len() == 7 && a.lateral && a.comentarios.iter().any(|c| c.texto == "Prazo confirmado")))?;
    p.foto("documento comentado")?;
    Ok(())
}

fn medir(p: &mut Prova, docs: &Path) -> Result<(), Erro> {
    let f = docs.join("Prancha.pdf");
    planta(&f)?;
    p.abrir(&f);
    p.esperar("abrir a prancha", |a| a.aba().is_some_and(|a| a.fase == Fase::Pronta && !a.folhas.is_empty()))?;
    p.clicar(&Acao::Grupo(Grupo::Medir))?;
    executar(&p.eu, Acao::Ajustar { inteira: true });
    p.foto("medir")?;
    // Na primeira vez, a escala vem antes
    p.clicar(&Acao::Usar(Ferramenta::Medir(Tipo::Distancia)))?;
    p.foto("escolher a escala")?;
    p.clicar(&Acao::Medir(Medir::PorEscala(50.0)))?;
    p.esperar("as linhas do desenho", |a| a.aba().is_some_and(|a| a.linhas.get(&0).is_some_and(|l| l.is_some())))?;
    // Do papel para a tela, um pouco fora do canto: a linha puxa o ponto
    let em = |p: &Prova, x: f32, y: f32| -> Result<(f32, f32), Erro> {
        let q = p.pagina()?;
        let k = p.da_aba(|a| a.zoom)? * crate::aba::PONTO;
        Ok((q.x + x * k + 3.0, q.y + (842.0 - y) * k - 3.0))
    };
    let valores = |p: &Prova| p.da_aba(|a| a.medidas.iter().map(|m| m.valor()).collect::<Vec<_>>());
    let confere = |p: &Prova, certos: &[&str]| -> Result<(), Erro> {
        p.descansar();
        let l = valores(p)?;
        if l == certos { Ok(()) } else { falha(format!("as medidas deram {l:?}, e não {certos:?}")) }
    };
    let (a, b) = (em(p, 200.0, 300.0)?, em(p, 600.0, 300.0)?);
    let v = p.versao();
    p.clicar_em(a.0, a.1);
    p.mandar(Evento::Moveu { x: b.0, y: b.1 });
    p.foto("medindo uma distância")?;
    p.clicar_em(b.0, b.1);
    p.mudou("medir a distância", v)?;
    confere(p, &["7,06 m"])?;
    // Arrastar de um ponto ao outro também mede
    let v = p.versao();
    let (a, b) = (em(p, 600.0, 500.0)?, em(p, 900.0, 500.0)?);
    p.arrastar(a, b);
    p.mudou("medir arrastando", v)?;
    confere(p, &["7,06 m", "5,29 m"])?;
    p.clicar(&Acao::Usar(Ferramenta::Medir(Tipo::Area)))?;
    let cantos = [(200.0, 300.0), (600.0, 300.0), (600.0, 500.0), (200.0, 500.0)];
    for c in cantos {
        let c = em(p, c.0, c.1)?;
        p.clicar_em(c.0, c.1);
    }
    p.foto("medindo uma área")?;
    let v = p.versao();
    let c = em(p, 200.0, 300.0)?;
    p.clicar_em(c.0, c.1);
    p.mudou("fechar a área", v)?;
    confere(p, &["7,06 m", "5,29 m", "24,89 m²"])?;
    // Backspace tira o ponto errado, Enter termina e Esc desiste
    p.clicar(&Acao::Usar(Ferramenta::Medir(Tipo::Perimetro)))?;
    for c in [cantos[0], cantos[1], cantos[2], (900.0, 200.0)] {
        let c = em(p, c.0, c.1)?;
        p.clicar_em(c.0, c.1);
    }
    let v = p.versao();
    p.mandar(Evento::Tecla { tecla: Key::BackSpace, ctrl: false, shift: false });
    p.mandar(Evento::Tecla { tecla: Key::Enter, ctrl: false, shift: false });
    p.mudou("terminar o perímetro", v)?;
    confere(p, &["7,06 m", "5,29 m", "24,89 m²", "10,58 m"])?;
    p.clicar_em(c.0, c.1);
    p.mandar(Evento::Tecla { tecla: Key::Escape, ctrl: false, shift: false });
    if p.da_aba(|a| a.medindo.pontos.is_some() || a.ferramenta.is_none())? {
        return falha("Esc não largou só a medida começada");
    }
    p.foto("medidas")?;

    // Escala tirada de uma distância conhecida: a sala tem 14 m, e não 7
    executar(&p.eu, Acao::Medir(Medir::Calibrar));
    let (a, b) = (em(p, 200.0, 500.0)?, em(p, 600.0, 500.0)?);
    p.clicar_em(a.0, a.1);
    p.clicar_em(b.0, b.1);
    p.escrever("14,11 m")?;
    p.foto("distância conhecida")?;
    p.clicar(&Acao::Confirmar)?;
    p.foto("refazer as medidas")?;
    let v = p.versao();
    p.clicar(&Acao::Medir(Medir::Refazer))?;
    p.mudou("refazer as medidas", v)?;
    confere(p, &["14,11 m", "10,58 m", "99,56 m²", "21,17 m"])?;
    let v = p.versao();
    executar(&p.eu, Acao::Desfazer);
    p.mudou("desfazer a escala", v)?;
    confere(p, &["7,06 m", "5,29 m", "24,89 m²", "10,58 m"])?;

    if p.da_aba(|a| a.escala)? != Some(50.0) {
        return falha("desfazer não voltou a escala do botão");
    }

    // A lista leva à medida, e Delete a exclui
    if p.eu.borrow().largura_lateral() > 0.0 {
        p.clicar(&Acao::Medir(Medir::Escolher(1)))?;
    } else {
        executar(&p.eu, Acao::Medir(Medir::Escolher(1)));
    }
    p.foto("medida escolhida")?;
    let v = p.versao();
    p.mandar(Evento::Tecla { tecla: Key::Delete, ctrl: false, shift: false });
    p.mudou("excluir a medida", v)?;
    confere(p, &["7,06 m", "24,89 m²", "10,58 m"])?;
    let csv = p.eu.borrow_mut().nome_da_tabela().ok_or(Erro::Falhou("a tabela não tem nome".into()))?;
    p.eu.borrow_mut().exportar_para(&csv);
    let t = std::fs::read_to_string(&csv)?;
    if !csv.ends_with("Prancha - medidas.csv") || t.lines().count() != 4 || !t.contains("Área 1;1;1:50;21,16") {
        return falha(format!("a tabela de medidas saiu assim: {t}"));
    }
    executar(&p.eu, Acao::Salvar);
    p.esperar("salvar as medidas", |a| a.aba().is_some_and(|a| !a.situacao.alterado))?;
    // Aberto de novo, o arquivo lembra das medidas e da escala
    let id = p.da_aba(|a| a.id)?;
    executar(&p.eu, Acao::FecharAba(id));
    p.abrir(&f);
    p.esperar("as medidas do arquivo", |a| a.aba().is_some_and(|a| a.medidas.len() == 3 && a.escala == Some(50.0)))?;
    Ok(())
}

/// Em qualquer largura, os comandos ficam dentro da faixa e nenhum encobre outro.
fn larguras(p: &mut Prova) -> Result<(), Erro> {
    let antes = p.eu.borrow().tamanho();
    for w in [720f32, 860.0, 1000.0, 1200.0] {
        p.redimensionar(w.min(antes.0), antes.1.min(700.0));
        for (g, uso) in [
            (Grupo::Comentar, None),
            (Grupo::Comentar, Some(Ferramenta::Caneta)),
            (Grupo::Comentar, Some(Ferramenta::Sublinhar)),
            (Grupo::Comentar, Some(Ferramenta::Forma(Forma::Retangulo))),
            (Grupo::Proteger, Some(Ferramenta::Tarjar)),
            (Grupo::Assinar, None),
            (Grupo::Medir, Some(Ferramenta::Medir(Tipo::Area))),
            (Grupo::Paginas, None),
            (Grupo::Paginas, Some(Ferramenta::Numerar)),
            (Grupo::Paginas, Some(Ferramenta::Cortar)),
        ] {
            p.eu.borrow_mut().grupo = Some(g);
            p.da_aba(|a| (a.ferramenta, a.corte) = (uso, (uso == Some(Ferramenta::Cortar)).then_some((0, crate::tela::r(50.0, 50.0, 200.0, 200.0)))))?;
            if w == 720.0 {
                p.foto(&format!("estreita {g:?} {uso:?}"))?;
            }
            p.eu.borrow_mut().sujo = true;
            p.descansar();
            let a = p.eu.borrow();
            let dir = a.tamanho().0;
            let l: Vec<R> = a.areas.iter().filter(|x| x.r.y > 40.0 && x.r.pe() < 133.0 && x.r.x > 48.0).map(|x| x.r).collect();
            for (i, x) in l.iter().enumerate() {
                if x.dir() > dir - 4.0 || l[..i].iter().any(|o| o.dentro(0.5).cruza(&x.dentro(0.5))) {
                    return falha(format!("com {w} de largura, um comando de {g:?} {uso:?} saiu do lugar: {} a {}", x.x, x.dir()));
                }
            }
        }
    }
    p.da_aba(|a| (a.ferramenta, a.corte) = (None, None))?;
    p.redimensionar(antes.0, antes.1);
    p.eu.borrow_mut().grupo = Some(Grupo::Comentar);
    Ok(())
}

/// Troca o tema e a cor de destaque como a pessoa trocaria, e confere que ficam guardados.
fn configuracoes(p: &mut Prova, pastas: &Pastas) -> Result<(), Erro> {
    p.clicar(&Acao::Ir(Lugar::Configuracoes))?;
    p.foto("configurações")?;
    let escuro = |p: &Prova| p.eu.borrow().tela.tema.escuro;
    p.clicar(&Acao::EscolherTema)?;
    p.foto("escolher o tema")?;
    p.clicar(&Acao::Tema(Escolha::Escuro))?;
    p.descansar();
    if !escuro(p) || ler_preferencias(pastas).tema != Escolha::Escuro {
        return falha("o tema escuro não ficou valendo");
    }
    p.foto("configurações no escuro")?;
    // Pelo teclado: abre a lista, desce um item e escolhe
    let onde = p.eu.borrow().focaveis().position(|a| a.acao == Acao::EscolherTema);
    p.eu.borrow_mut().foco = onde;
    let tecla = |tecla: Key| Evento::Tecla { tecla, ctrl: false, shift: false };
    p.mandar(tecla(Key::Enter));
    p.descansar();
    p.mandar(tecla(Key::Down));
    p.mandar(tecla(Key::Down));
    p.foto("tema pelo teclado")?;
    p.mandar(tecla(Key::Enter));
    p.descansar();
    if escuro(p) || ler_preferencias(pastas).tema != Escolha::Windows {
        return falha("escolher o tema pelo teclado não voltou ao do Windows");
    }
    if p.eu.borrow().tons.is_some() {
        let cor = p.eu.borrow().tela.tema.primaria;
        p.clicar(&Acao::Destaque)?;
        p.descansar();
        if p.eu.borrow().tela.tema.primaria == cor || ler_preferencias(pastas).destaque {
            return falha("a cor de destaque não mudou");
        }
        p.foto("destaque framboesa")?;
        p.clicar(&Acao::Destaque)?;
    }
    if p.eu.borrow().mica_pode {
        p.clicar(&Acao::Mica)?;
        if ler_preferencias(pastas).mica != Some(true) {
            return falha("o Mica não ficou guardado");
        }
        p.clicar(&Acao::Mica)?;
    }
    Ok(())
}

/// A barra de título é do programa, mas quem arrasta, maximiza e redimensiona é o Windows.
fn moldura(p: &mut Prova) -> Result<(), Erro> {
    if !p.eu.borrow().moldura {
        if cfg!(windows) {
            return falha("a barra de título do programa não entrou");
        }
        // Aqui os botões não mudam a janela, mas o clique tem de chegar neles
        p.eu.borrow_mut().moldura = true;
        p.foto("botões da janela")?;
        let w = p.eu.borrow().tamanho().0;
        p.mandar(Evento::Apertou { x: w - 70.0, y: 20.0, botao: 1, cliques: 0 });
        p.mandar(Evento::Moveu { x: w - 68.0, y: 21.0 });
        let (dentro, fora) = (p.eu.borrow().botao_solto(w - 68.0, 21.0), p.eu.borrow().botao_solto(w / 2.0, 300.0));
        p.mandar(Evento::Soltou { x: w - 68.0, y: 21.0 });
        p.eu.borrow_mut().moldura = false;
        if dentro != Some(Acao::Janela(Botao::Maximizar)) || fora.is_some() {
            return falha(format!("soltar o mouse no botão de maximizar deu {dentro:?}, e fora dele, {fora:?}"));
        }
        return Ok(());
    }
    p.descansar();
    let (w, h) = p.eu.borrow().tamanho();
    let ver = |x: f32, y: f32| {
        let a = p.eu.borrow();
        crate::win::o_que_ha_em(a.janela.raw_handle() as _, a.tela.p(x), a.tela.p(y))
    };
    for (x, y, certo) in [
        (20.0, 20.0, "barra"),
        (w - 160.0, 20.0, "barra"),
        (w - 120.0, 20.0, "programa"),
        (w - 70.0, 20.0, "maximizar"),
        (w - 20.0, 20.0, "programa"),
        (100.0, 20.0, "programa"),
        (w / 2.0, h / 2.0, "programa"),
        (w / 2.0, 1.0, "borda de cima"),
    ] {
        let e = ver(x, y);
        if e != certo {
            return falha(format!("em {x} x {y} a janela tem {e}, e não {certo}"));
        }
    }
    // Apertar num botão da janela e soltar fora dele desiste
    p.mandar(Evento::Apertou { x: w - 70.0, y: 20.0, botao: 1, cliques: 0 });
    p.mandar(Evento::Moveu { x: w / 2.0, y: h / 2.0 });
    p.mandar(Evento::Soltou { x: w / 2.0, y: h / 2.0 });
    p.descansar();
    if p.eu.borrow().janela.maximize_active() {
        return falha("a janela maximizou sem o clique terminar no botão");
    }
    p.clicar(&Acao::Janela(Botao::Maximizar))?;
    p.esperar("maximizar", |a| a.janela.maximize_active())?;
    p.foto("maximizada")?;
    p.clicar(&Acao::Janela(Botao::Maximizar))?;
    p.esperar("restaurar", |a| !a.janela.maximize_active())?;
    p.descansar();
    let agora = p.eu.borrow().tamanho();
    if (agora.0 - w).abs() > 1.0 || (agora.1 - h).abs() > 1.0 {
        return falha(format!("a janela voltou com {agora:?}, e não {:?}", (w, h)));
    }
    Ok(())
}

fn paginas(p: &Path) -> Result<i32, Erro> {
    Ok(abrir(p)?.page_count()?)
}

/// Usa cada ferramenta e o conversor pela janela e confere os arquivos gerados.
fn ferramentas(p: &mut Prova, docs: &Path) -> Result<(), Erro> {
    let pasta = docs.join("Ferramentas");
    std::fs::create_dir_all(&pasta)?;
    let em = |n: &str| pasta.join(n);
    for n in ["Notas da obra.md", "Armaduras.csv", "Com senha.pdf"] {
        std::fs::copy(docs.join(n), em(n))?;
    }
    let folhas: String = (1..=5).map(|k| format!("<div{}><h1>Folha {k}</h1><p>Ensaio de carga {k}</p></div>", if k < 5 { " style='page-break-after:always'" } else { "" })).collect();
    html_para_pdf(&format!("<html><body>{folhas}</body></html>"), &em("Ensaio.pdf"), false)?;
    let foto = desenhar(&abrir(&em("Ensaio.pdf"))?, 0, 1.0)?;
    let foto = image::RgbImage::from_raw(foto.w as u32, foto.h as u32, foto.rgb).ok_or(Erro::Falhou("foto de exemplo".into()))?;
    for n in ["Foto 1.png", "Foto 2.png"] {
        foto.save(em(n)).map_err(|e| Erro::Falhou(e.to_string()))?;
    }
    let original = std::fs::read(em("Ensaio.pdf"))?;
    let conferir = |certo: bool, m: &str| if certo { Ok(()) } else { falha(m) };
    let nomes = |l: &[PathBuf]| l.iter().map(|p| nucleo::arquivo::nome(p)).collect::<Vec<_>>();

    // Conversor: vários de uma vez, um com problema, e depois todos num PDF só
    p.clicar(&Acao::Ir(Lugar::Bancada(Qual::Converter)))?;
    p.foto("conversor vazio")?;
    p.soltar(&["Notas da obra.md", "Armaduras.csv", "Com senha.pdf"].map(em), None)?;
    p.clicar(&Acao::Mudar(Mudar::Alvo("docx")))?;
    p.foto("conversor")?;
    let l = p.fazer()?;
    conferir(nomes(&l) == ["Notas da obra.docx", "Armaduras.docx"], &format!("a conversão gerou {:?}", nomes(&l)))?;
    let falhou = p.eu.borrow_mut().bancada().is_some_and(|b| matches!(&b.itens[2].estado, Estado::Falhou(m) if m.contains("senha")));
    conferir(falhou, "o arquivo com senha não foi apontado")?;
    p.foto("conversor pronto")?;
    p.clicar(&Acao::Mudar(Mudar::Tirar(2)))?;
    p.clicar(&Acao::Mudar(Mudar::Alvo("pdf")))?;
    p.clicar(&Acao::Mudar(Mudar::Junto))?;
    p.clicar(&Acao::Mudar(Mudar::Subir(1)))?;
    let l = p.fazer()?;
    conferir(nomes(&l) == ["Documentos juntos.pdf"], &format!("juntar no conversor gerou {:?}", nomes(&l)))?;
    let t = texto(&abrir(&l[0])?)?;
    conferir(t.find("Quantidade") < t.find("Concretagem"), "a ordem da lista não foi respeitada")?;
    p.clicar(&Acao::Mudar(Mudar::Limpar))?;
    p.soltar(&[em("Ensaio.pdf")], None)?;
    p.clicar(&Acao::Mudar(Mudar::Alvo("jpg")))?;
    let l = p.fazer()?;
    conferir(l.len() == 5, &format!("5 páginas viraram {} imagens", l.len()))?;
    p.eu.borrow_mut().escuro = Some(true);
    p.foto("conversor à noite")?;
    p.eu.borrow_mut().escuro = Some(false);

    // Ferramentas, soltando o arquivo em cima de cada uma
    let abrir_com = |p: &Prova, q: Qual, l: &[PathBuf]| -> Result<(), Erro> {
        p.clicar(&Acao::Ir(Lugar::Ferramentas))?;
        p.soltar(l, Some(&Acao::Ferramenta(q)))
    };
    p.clicar(&Acao::Ir(Lugar::Ferramentas))?;
    p.foto("ferramentas")?;

    abrir_com(p, Qual::Juntar, &[em("Ensaio.pdf"), em("Notas da obra.md")])?;
    p.foto("juntar")?;
    let l = p.fazer()?;
    conferir(nomes(&l) == ["Documentos juntos (2).pdf"] && paginas(&l[0])? == 6, &format!("juntar gerou {:?}", nomes(&l)))?;

    abrir_com(p, Qual::Dividir, &[em("Ensaio.pdf")])?;
    p.esperar("as páginas de Dividir", |a| a.bancada().is_some_and(|b| b.folhas.as_ref().is_some_and(|f| f.minis.len() == 5)))?;
    p.ficha(Ficha::Intervalos, "4-9")?;
    conferir(p.clicar(&Acao::Comecar).is_err(), "dividir aceitou páginas que não existem")?;
    p.ficha(Ficha::Intervalos, "4-5")?;
    p.clicar(&Acao::Mudar(Mudar::Tocar(0)))?;
    p.foto("dividir")?;
    let l = p.fazer()?;
    conferir(nomes(&l) == ["Ensaio - páginas 1, 4-5.pdf"] && paginas(&l[0])? == 3, &format!("dividir gerou {:?}", nomes(&l)))?;
    p.clicar(&Acao::Mudar(Mudar::CadaPagina(true)))?;
    let l = p.fazer()?;
    conferir(l.len() == 1 && std::fs::read_dir(&l[0])?.count() == 5, "separar não criou uma pasta com 5 arquivos")?;

    abrir_com(p, Qual::Organizar, &[em("Ensaio.pdf")])?;
    p.esperar("as páginas de Organizar", |a| a.bancada().is_some_and(|b| b.folhas.as_ref().is_some_and(|f| f.minis.len() == 5) && b.celulas.len() == 5))?;
    let celulas = p.eu.borrow_mut().bancada().map(|b| b.celulas.clone()).unwrap_or_default();
    p.arrastar((celulas[0].cx(), celulas[0].cy()), (celulas[2].cx() + 30.0, celulas[2].cy()));
    p.clicar(&Acao::Mudar(Mudar::Girar))?;
    p.clicar(&Acao::Mudar(Mudar::Tocar(0)))?;
    p.clicar(&Acao::Mudar(Mudar::ApagarPagina))?;
    p.foto("organizar")?;
    let ordem = p.eu.borrow_mut().bancada().map(|b| b.ordem.clone()).unwrap_or_default();
    conferir(ordem == [(2, 0), (0, 1), (3, 0), (4, 0)], &format!("a ordem das páginas ficou {ordem:?}"))?;
    let l = p.fazer()?;
    let d = abrir(&l[0])?;
    let b = d.load_page(1)?.bounds()?;
    conferir(texto(&d)?.starts_with("Folha 3") && b.width() > b.height(), "as páginas organizadas não estão como na tela")?;

    // Outro arquivo no lugar deste: as páginas são as dele
    p.soltar(&l, None)?;
    p.esperar("as páginas do outro arquivo", |a| a.bancada().is_some_and(|b| b.ordem.len() == 4 && b.ordem.iter().enumerate().all(|(i, x)| *x == (i, 0))))?;

    abrir_com(p, Qual::Comprimir, &[em("Ensaio.pdf")])?;
    p.fazer()?;
    p.foto("comprimir")?;
    let resumo = p.eu.borrow_mut().bancada().and_then(|b| b.resumo());
    conferir(resumo.is_some_and(|r| !r.1), "comprimir não deu resultado")?;

    abrir_com(p, Qual::Fotos, &[em("Foto 1.png"), em("Foto 2.png"), em("Notas da obra.md")])?;
    let l = p.fazer()?;
    conferir(nomes(&l) == ["Imagens.pdf"] && paginas(&l[0])? == 2, "as fotos não viraram um PDF de 2 páginas")?;

    abrir_com(p, Qual::Ler, &[em("Foto 1.png")])?;
    let l = p.fazer()?;
    conferir(l.len() == 1 && texto(&abrir(&l[0])?)?.contains("Ensaio de carga"), "o texto da foto não foi reconhecido")?;
    p.foto("reconhecer texto")?;

    abrir_com(p, Qual::Senha, &[em("Ensaio.pdf")])?;
    p.ficha(Ficha::Senha, "obra 1")?;
    p.ficha(Ficha::Repetida, "obra 2")?;
    p.foto("pôr senha")?;
    conferir(p.clicar(&Acao::Comecar).is_err(), "senhas diferentes foram aceitas")?;
    p.ficha(Ficha::Repetida, "obra 1")?;
    let l = p.fazer()?;
    conferir(abrir(&l[0]).err() == Some(Erro::Senha), "a cópia abriu sem senha")?;
    p.clicar(&Acao::Mudar(Mudar::Limpar)).or(p.clicar(&Acao::Mudar(Mudar::Tirar(0))))?;
    p.soltar(&l, None)?;
    p.clicar(&Acao::Mudar(Mudar::TirarSenha(true)))?;
    p.ficha(Ficha::Senha, "outra")?;
    conferir(p.fazer()?.is_empty(), "uma senha errada foi aceita")?;
    p.ficha(Ficha::Senha, "obra 1")?;
    let l = p.fazer()?;
    conferir(l.len() == 1 && paginas(&l[0])? == 5, "a senha não foi tirada")?;

    // Limpar dados ocultos: o que se lê continua, e o resto sai
    let anotado = em("Anotado.pdf");
    std::fs::copy(em("Ensaio.pdf"), &anotado)?;
    let mut e = Editor::abrir(&anotado, "")?;
    e.nota(0, 200.0, 200.0, "Rever com o cliente", [1.0, 0.8, 0.2])?;
    e.salvar()?;
    drop(e);
    abrir_com(p, Qual::Ocultos, &[anotado])?;
    p.foto("limpar dados ocultos")?;
    let l = p.fazer()?;
    p.foto("dados ocultos limpos")?;
    let limpo = Editor::abrir(l.first().ok_or(Erro::Falhou("a limpeza não criou nada".into()))?, "")?;
    conferir(
        nomes(&l) == ["Anotado - limpo.pdf"] && limpo.comentarios(&mut Default::default())?.is_empty() && paginas(&l[0])? == 5,
        "a cópia limpa não está certa",
    )?;
    drop(limpo);

    // Criar um PDF em branco, que abre numa aba
    p.clicar(&Acao::Ir(Lugar::Ferramentas))?;
    p.clicar(&Acao::Ferramenta(Qual::EmBranco))?;
    p.ficha(Ficha::Quantas, "0")?;
    conferir(p.clicar(&Acao::Comecar).is_err(), "um PDF sem páginas foi aceito")?;
    p.ficha(Ficha::Quantas, "3")?;
    p.clicar(&Acao::Mudar(Mudar::Papel(1)))?;
    p.clicar(&Acao::Mudar(Mudar::Deitada(true)))?;
    p.foto("pdf em branco")?;
    DESTINO.set(Some(em("Sem título.pdf")));
    p.clicar(&Acao::Comecar)?;
    p.esperar("abrir o PDF em branco", |a| {
        a.aba().is_some_and(|a| a.fase == Fase::Pronta && a.nome() == "Sem título.pdf" && a.tamanhos.len() == 3 && a.tamanhos[0].0 > 1190.0)
    })?;

    // Do que foi copiado: um texto passa pela área de transferência de verdade
    let texto_copiado = "Lista de compras\nCimento e areia";
    fltk::app::copy2(texto_copiado);
    fltk::app::copy(texto_copiado);
    p.descansar();
    DESTINO.set(Some(em("Copiado.pdf")));
    p.clicar(&Acao::Ir(Lugar::Ferramentas))?;
    p.clicar(&Acao::Ferramenta(Qual::Copiado))?;
    p.esperar("abrir o PDF do texto copiado", |a| a.aba().is_some_and(|a| a.fase == Fase::Pronta && a.nome() == "Copiado.pdf"))?;
    conferir(texto(&abrir(&em("Copiado.pdf"))?)?.contains("Cimento e areia"), "o texto copiado não está no PDF")?;
    let foto = crate::bancada::Copiado::Imagem(nucleo::imagem::abrir(&em("Foto 1.png"))?);
    let f = crate::bancada::pdf_do_copiado(&foto, &em("Imagem copiada.pdf"))?;
    conferir(paginas(&f)? == 1, "a imagem copiada não virou uma página")?;

    // No Windows, a imagem também passa pela área de transferência
    if cfg!(windows) {
        let foto = em("Foto 1.png");
        let c = format!(
            "Add-Type -AssemblyName System.Windows.Forms, System.Drawing; [Windows.Forms.Clipboard]::SetImage([Drawing.Image]::FromFile('{}'))",
            foto.display()
        );
        let r = std::process::Command::new("powershell").args(["-NoProfile", "-STA", "-Command", &c]).status()?;
        conferir(r.success(), "a imagem não foi copiada")?;
        DESTINO.set(Some(em("Foto copiada.pdf")));
        p.clicar(&Acao::Ir(Lugar::Ferramentas))?;
        p.clicar(&Acao::Ferramenta(Qual::Copiado))?;
        p.esperar("abrir o PDF da imagem copiada", |a| a.aba().is_some_and(|a| a.fase == Fase::Pronta && a.nome() == "Foto copiada.pdf"))?;
        let i = nucleo::imagem::abrir(&foto)?;
        let b = abrir(&em("Foto copiada.pdf"))?.load_page(0)?.bounds()?;
        let (certa, saiu) = (i.width() as f32 / i.height() as f32, b.width() / b.height());
        conferir((certa - saiu).abs() < 0.02, &format!("a imagem copiada saiu com outra proporção: {certa} e {saiu}"))?;
        p.foto("imagem copiada")?;
    }

    // Comparar duas versões, soltas fora de ordem
    let (antiga, nova) = (em("Contrato v1.pdf"), em("Contrato v2.pdf"));
    let contrato = |meses: &str, multa: &str, fim: &str| {
        format!(
            "<html><body><h1>Contrato de locação</h1><p>A locação vale por {meses}, contados da entrega das chaves.</p>\
             <p>A multa por atraso é de {multa} por cento do valor do aluguel.</p>{fim}<p>O foro é o de Santos.</p></body></html>"
        )
    };
    nucleo::pdf::html_para_pdf(&contrato("trinta meses", "dez", "<p>O reajuste é anual, pelo IGP-M.</p>"), &antiga, false)?;
    std::thread::sleep(Duration::from_millis(30));
    nucleo::pdf::html_para_pdf(&contrato("trinta e seis meses", "cinco", ""), &nova, false)?;
    let mut e = Editor::abrir(&nova, "")?;
    e.forma(0, nucleo::comentarios::Forma::Elipse, (300.0, 500.0), (420.0, 580.0), [0.1, 0.3, 0.8], 2.0)?;
    e.salvar()?;
    drop(e);
    abrir_com(p, Qual::Comparar, &[nova.clone(), antiga.clone()])?;
    p.foto("comparar versões")?;
    p.clicar(&Acao::Comecar)?;
    p.esperar("a comparação", |a| a.aba().is_some_and(|a| a.fase == Fase::Pronta && a.comparacao.as_ref().is_some_and(|c| c.atual == Some(0))))?;
    p.da_aba(|a| {
        let l: Vec<_> = a.comparacao.iter().flat_map(|c| &c.mudancas).map(|d| (d.antes.clone(), d.agora.clone())).collect();
        println!("mudanças: {l:?}");
    })?;
    p.descansar();
    p.foto("mudança escolhida")?;
    p.clicar(&Acao::Comparar(Comparar::Proxima))?;
    p.descansar();
    p.foto("texto trocado")?;
    p.clicar(&Acao::Comparar(Comparar::Escolher(2)))?;
    p.descansar();
    p.foto("texto removido")?;
    let certas = p.da_aba(|a| {
        a.nome() == "Contrato v2.pdf"
            && a.comparacao.as_ref().is_some_and(|c| {
                c.antiga == "Contrato v1.pdf"
                    && c.atual == Some(2)
                    && c.mudancas.iter().map(|d| (d.antes.as_str(), d.agora.as_str())).eq([
                        ("", "e seis"),
                        ("dez", "cinco"),
                        ("O reajuste é anual, pelo IGP-M.", ""),
                        ("", ""),
                    ])
            })
    })?;
    conferir(certas, "as mudanças não são as esperadas")?;
    p.clicar(&Acao::Comparar(Comparar::Fechar))?;
    conferir(p.da_aba(|a| a.comparacao.is_none())?, "a comparação não fechou")?;
    let igual = em("Contrato v1 igual.pdf");
    std::fs::copy(&antiga, &igual)?;
    p.clicar(&Acao::Ir(Lugar::Ferramentas))?;
    p.clicar(&Acao::Ferramenta(Qual::Comparar))?;
    p.clicar(&Acao::Mudar(Mudar::Limpar))?;
    p.soltar(&[antiga, igual], None)?;
    p.clicar(&Acao::Comecar)?;
    p.esperar("dizer que são iguais", |a| a.bancada().is_some_and(|b| b.resumo().is_some_and(|r| r.0.contains("iguais"))))?;
    p.foto("versões iguais")?;

    // Marca-d'água em dois arquivos, com a prévia, e depois com uma imagem
    let em_dia = |a: &mut App| a.bancada().is_some_and(|b| b.falta_previa().is_none() && !b.previa.andando && b.previa.imagem.is_some());
    abrir_com(p, Qual::Marca, &[em("Contrato v1.pdf"), em("Ensaio.pdf")])?;
    p.esperar("a prévia da marca", em_dia)?;
    p.foto("marca-d'água")?;
    p.clicar(&Acao::Mudar(Mudar::Marca("CÓPIA")))?;
    p.clicar(&Acao::Mudar(Mudar::CorDaMarca(1)))?;
    p.esperar("a prévia nova", em_dia)?;
    p.foto("marca vermelha")?;
    let l = p.fazer()?;
    conferir(nomes(&l) == ["Contrato v1 - com marca.pdf", "Ensaio - com marca.pdf"], "a marca não saiu nos dois arquivos")?;
    conferir(texto(&abrir(&l[1])?)?.matches("CÓPIA").count() == 5, "a marca não está em todas as páginas")?;
    p.clicar(&Acao::Mudar(Mudar::ComImagem(true)))?;
    conferir(p.clicar(&Acao::Comecar).is_err(), "uma marca sem imagem foi aceita")?;
    let logo = nucleo::imagem::codificar(&nucleo::imagem::abrir(&em("Foto 1.png"))?, "png", 100)?;
    p.eu.borrow_mut().bancada().ok_or(Erro::Cancelado)?.por_logo("Foto 1.png".into(), logo);
    p.descansar();
    p.esperar("a prévia da imagem", em_dia)?;
    p.foto("marca de imagem")?;
    conferir(p.fazer()?.len() == 2, "a marca de imagem não saiu")?;

    // Cabeçalho e rodapé, com os campos que mudam em cada página
    abrir_com(p, Qual::Cabecalho, &[em("Ensaio.pdf")])?;
    conferir(p.clicar(&Acao::Comecar).is_err(), "um cabeçalho vazio foi aceito")?;
    p.ficha(Ficha::Cabecalho(0), "Construtora Ação")?;
    p.clicar(&Acao::Mudar(Mudar::Dado("{data}")))?;
    let junto = p.eu.borrow_mut().bancada().is_some_and(|b| b.valor(Ficha::Cabecalho(0)) == "Construtora Ação {data}");
    conferir(junto, "a data não entrou no campo certo")?;
    p.ficha(Ficha::Cabecalho(5), "Folha {página} de {total}")?;
    p.esperar("a prévia do cabeçalho", em_dia)?;
    p.foto("cabeçalho e rodapé")?;
    let l = p.fazer()?;
    let s = texto(&abrir(l.first().ok_or(Erro::Falhou("o cabeçalho não saiu".into()))?)?)?;
    conferir(nomes(&l) == ["Ensaio - com cabeçalho.pdf"] && s.contains("Folha 5 de 5") && s.matches("Construtora Ação").count() == 5, "o cabeçalho não está certo")?;

    // As que abrem o editor já no comando certo
    for (q, g, uso) in [
        (Qual::Inserir, Grupo::Paginas, None),
        (Qual::Numerar, Grupo::Paginas, Some(Ferramenta::Numerar)),
        (Qual::Cortar, Grupo::Paginas, Some(Ferramenta::Cortar)),
        (Qual::Comentar, Grupo::Comentar, None),
        (Qual::Medir, Grupo::Medir, None),
    ] {
        abrir_com(p, q, &[em("Copiado.pdf")])?;
        p.esperar(q.titulo(), |a| a.grupo == Some(g) && a.aba().is_some_and(|a| a.fase == Fase::Pronta && a.ferramenta == uso))?;
        p.da_aba(|a| (a.ferramenta, a.corte) = (None, None))?;
    }

    // Renomear: prévia, subpasta e desfazer
    let fotos = [em("Foto 1.png"), em("Foto 2.png")];
    abrir_com(p, Qual::Renomear, &fotos)?;
    p.ficha(Ficha::Novo, "Fachada ")?;
    p.clicar(&Acao::Mudar(Mudar::Dado("{n}")))?;
    p.mandar(Evento::Terminou(true));
    p.foto("renomear")?;
    p.clicar(&Acao::Mudar(Mudar::Casas(3)))?;
    p.clicar(&Acao::Comecar)?;
    p.esperar("renomear", |a| a.tarefa.is_none())?;
    conferir(em("Fachada 001.png").exists() && em("Fachada 002.png").exists() && !fotos[0].exists(), "os nomes não mudaram")?;
    p.foto("renomeado")?;
    p.clicar(&Acao::DesfazerNomes)?;
    conferir(fotos.iter().all(|f| f.exists()) && !em("Fachada 001.png").exists(), "desfazer não voltou os nomes")?;

    // Janela pequena: tudo continua ao alcance
    let antes = p.eu.borrow().tamanho();
    p.redimensionar(740.0, 520.0);
    p.foto("renomear em janela pequena")?;
    let max = p.eu.borrow_mut().bancada().map_or(0.0, |b| b.maximo.1);
    let (x, _) = p.eu.borrow().coluna_das_opcoes();
    p.mandar(Evento::Roda { x: x + 20.0, y: 250.0, dx: 0.0, dy: 100.0 });
    conferir(max > 0.0 && p.eu.borrow_mut().bancada().is_some_and(|b| b.rolagem_opcoes == max), "as opções não rolaram até o fim")?;
    p.clicar(&Acao::Mudar(Mudar::Letras(nucleo::renomear::Letras::Maiusculas)))?;
    p.clicar(&Acao::Ir(Lugar::Bancada(Qual::Converter)))?;
    p.foto("conversor em janela pequena")?;
    p.clicar(&Acao::Ir(Lugar::Ferramentas))?;
    p.foto("ferramentas em janela pequena")?;
    // Em qualquer largura, os cartões têm o mesmo tamanho e nenhum passa da janela
    for largura in [700.0, 860.0, 980.0, 1100.0, 1240.0] {
        p.redimensionar(largura, antes.1);
        let a = p.eu.borrow();
        let (w, h) = a.tamanho();
        // O pé da janela corta os últimos, que ficam de fora da conta
        let l: Vec<_> = a.vivas().iter().filter(|x| matches!(x.acao, Acao::Ferramenta(_)) && x.r.pe() < h - 1.0).map(|x| x.r).collect();
        let igual = l.iter().all(|r| (r.h - l[0].h).abs() < 0.5 && (r.w - l[0].w).abs() < 0.5 && r.dir() <= w);
        conferir(l.len() > 5 && igual, "os cartões das ferramentas ficaram de tamanhos diferentes")?;
    }
    p.redimensionar(740.0, 520.0);
    p.clicar(&Acao::Ir(Lugar::Configuracoes))?;
    p.foto("configurações em janela pequena")?;
    // Com muitas abas, a da frente continua à vista
    let id = p.eu.borrow().abas[0].id;
    let ultima = p.eu.borrow().abas.last().map_or(id, |a| a.id);
    for id in [id, ultima] {
        executar(&p.eu, Acao::Ir(Lugar::Documento(id)));
        p.foto("abas em janela pequena")?;
        if !p.eu.borrow().areas.iter().any(|a| a.acao == Acao::Ir(Lugar::Documento(id))) {
            return falha("a aba da frente sumiu da barra");
        }
    }
    p.redimensionar(antes.0, antes.1);

    // As que usam o editor
    abrir_com(p, Qual::Tarjar, &[em("Ensaio.pdf")])?;
    p.esperar("a tarja no editor", |a| a.aba().is_some_and(|a| a.ferramenta == Some(Ferramenta::Tarjar)))?;
    abrir_com(p, Qual::Assinar, &[em("Ensaio.pdf")])?;
    p.esperar("a assinatura no editor", |a| a.assina.is_some())?;
    executar(&p.eu, Acao::Voltar);

    // Cancelar no meio
    p.clicar(&Acao::Ir(Lugar::Bancada(Qual::Converter)))?;
    p.clicar(&Acao::Mudar(Mudar::Alvo("png")))?;
    p.clicar(&Acao::Mudar(Mudar::Dpi(300)))?;
    executar(&p.eu, Acao::Comecar);
    executar(&p.eu, Acao::Parar);
    p.esperar("cancelar", |a| a.tarefa.is_none())?;
    conferir(!em("Ensaio.png").exists(), "o cancelamento deixou um arquivo pela metade")?;
    conferir(std::fs::read(em("Ensaio.pdf"))? == original, "uma ferramenta mudou o original")?;
    let resto: Vec<String> = std::fs::read_dir(&pasta)?.filter_map(|e| Some(e.ok()?.file_name().to_string_lossy().into_owned())).filter(|n| n.starts_with('~') || n.contains(".tmp")).collect();
    conferir(resto.is_empty(), &format!("sobraram arquivos provisórios: {resto:?}"))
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
