// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Yago Roberto Reis Costa
//! O estado da janela e o que cada clique e cada tecla fazem.

use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

use fltk::enums::{CallbackTrigger, Cursor, Event, FrameType, Key};
use fltk::frame::Frame;
use fltk::image::RgbImage;
use fltk::input::{Input, InputType};
use fltk::prelude::*;
use fltk::text::{TextBuffer, TextDisplay, WrapMode};
use fltk::window::Window;
use fltk::{app, dialog, printer};
use nucleo::arquivo::{livre, nome, sem_extensao};
use nucleo::assinatura::{de_tracos, preparar, transparente};
use nucleo::conv::texto::decodificar;
use nucleo::comentarios::{Forma, Traco};
use nucleo::editor::Campo;
use nucleo::folhas::{Canto, Formato, Numeracao};
use nucleo::leitor::{Destino, Tipo, tipo};
use nucleo::reconhecer::Motores;
use nucleo::{Erro, Imagem, imagem};
use guardado::aparencia::{Destaque, Tons, para_zoom, tema};
use guardado::{self, Escolha, Pastas, Preferencias, Recente};

use crate::comentar::{Comentar, contorno, regular};
use crate::folhas::{Copiadas, Folha};
use crate::aba::{Aba, Fase, Ferramenta, PONTO, Posta};
use crate::comparacao::{Comparacao, Comparar};
use crate::bancada::{self, Bancada, Copiado, Estado, Ficha, Mudar, Novidade, Qual, Tarefa};
use crate::medir::Medir;
use crate::motor::{Depois, Motor, Pedido, Querer, Resposta, Tocado};
use crate::tela::{FIXA, NORMAL, R, Tela, cor, para_tela, r};
use crate::win::{self, Botao};

/// Um texto maior que isto trava a janela.
const MAIOR_TEXTO: u64 = 30 << 20;

pub const CORES: [(&str, u32); 6] =
    [("Amarelo", 0xFFD54A), ("Verde", 0x6FD38F), ("Azul", 0x2F6FE0), ("Vermelho", 0xD1386A), ("Roxo", 0x8E5BD8), ("Preto", 0x1B1D22)];

const IMAGENS: &str = "Imagens\t*.{png,jpg,jpeg,webp,bmp,gif,tif,tiff,heic,heif,avif}";
const NADA_COPIADO: &str = "Copie antes uma imagem ou um texto";

/// O papel de uma nota.
const NOTA: u32 = 0xFFF6D1;

/// Os tipos que o programa lê, para o "Abrir com" do Windows.
pub const TIPOS: [&str; 31] = [
    "pdf", "xps", "oxps", "epub", "mobi", "fb2", "cbz", "cbt", "svg", "md", "markdown", "html", "htm", "csv", "tsv", "json", "txt", "log", "srt", "vtt",
    "jpg", "jpeg", "png", "webp", "gif", "bmp", "tif", "tiff", "heic", "heif", "avif",
];

/// O arquivo com as licenças dos componentes, que fica ao lado do programa.
pub fn licencas() -> Option<PathBuf> {
    std::env::current_exe().ok().map(|e| e.with_file_name("LICENCAS.txt")).filter(|p| p.exists())
}

/// Altura da barra de título, com as abas, e da barra do pé do documento.
pub const BARRA: f32 = 40.0;
pub const STATUS: f32 = 32.0;

/// Tamanho da área para desenhar a assinatura.
pub const PAPEL: (f32, f32) = (520.0, 200.0);

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Lugar {
    Recentes,
    Configuracoes,
    Ferramentas,
    Bancada(Qual),
    /// O documento com este número.
    Documento(u64),
}

/// Os grupos de comandos da barra do documento.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Grupo {
    Comentar,
    Paginas,
    Medir,
    Assinar,
    Proteger,
}

impl Grupo {
    pub const TODOS: [(Grupo, &str); 5] = [
        (Grupo::Comentar, "Comentar"),
        (Grupo::Paginas, "Páginas"),
        (Grupo::Medir, "Medir"),
        (Grupo::Assinar, "Assinar"),
        (Grupo::Proteger, "Proteger"),
    ];

    fn da(f: Ferramenta) -> Grupo {
        match f {
            Ferramenta::Marcar | Ferramenta::Sublinhar | Ferramenta::Riscar | Ferramenta::Nota => Grupo::Comentar,
            Ferramenta::Caneta | Ferramenta::Texto | Ferramenta::Forma(_) => Grupo::Comentar,
            Ferramenta::Numerar | Ferramenta::Cortar => Grupo::Paginas,
            Ferramenta::Medir(_) => Grupo::Medir,
            Ferramenta::Tarjar => Grupo::Proteger,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Acao {
    Nada,
    Ir(Lugar),
    Escolher,
    Abrir(PathBuf),
    FecharAba(u64),
    Descartar(u64),
    Filtro(Option<String>),
    TirarRecente(PathBuf),
    LimparRecentes,
    Digitar(Uso),
    /// Mostra os comandos de um grupo; de novo, esconde.
    Grupo(Grupo),
    Folha(Folha),
    Medir(Medir),
    Comentar(Comentar),
    Comparar(Comparar),
    Usar(Ferramenta),
    PorCor(usize),
    Espessura(f32),
    Letra(f32),
    Desfazer,
    Refazer,
    Zoom(f32),
    Ajustar { inteira: bool },
    Buscar,
    Proximo(isize),
    FecharBusca,
    IrPara,
    Pagina(usize),
    Mais,
    Painel(char),
    Duas,
    Noturno,
    Copiar,
    Tudo,
    Salvar,
    SalvarPorCima,
    SalvarComo,
    Imprimir,
    AbrirPasta,
    PastaDe(PathBuf),
    Tarjar,
    TarjarEm,
    Assinar,
    AssinaturaDesenhada,
    AssinaturaImagem,
    AssinaturaGuardada,
    AssinaturaLimpar,
    AssinaturaEsquecer,
    FixarAssinatura,
    ApagarAnotacao,
    /// Opção escolhida num campo de lista do formulário.
    Opcao { pagina: usize, x: f32, y: f32, valor: String },
    /// Volta um passo: fecha o que estiver por cima ou larga a ferramenta.
    Voltar,
    Confirmar,
    AbrirFora,
    Site(&'static str),
    Sair,
    /// Vai para uma ferramenta; as que usam o editor pedem o arquivo antes.
    Ferramenta(Qual),
    CriarDoCopiado,
    ImagemDaMarca,
    /// Leva um arquivo para uma ferramenta.
    Levar(Qual, PathBuf),
    Mudar(Mudar),
    Acrescentar,
    PastaInteira,
    TrocarDestino,
    /// Escolhe outra pasta, ou volta à de cada original.
    Destino(bool),
    Comecar,
    Parar,
    PararESair,
    DesfazerNomes,
    AbrirGerado(PathBuf),
    /// Entra no "Abrir com" do Windows, ou sai.
    AbrirCom(bool),
    Licencas,
    /// Minimizar, maximizar ou fechar a janela.
    Janela(Botao),
    EscolherTema,
    Tema(Escolha),
    Mica,
    Destaque,
}

/// Para que serve o campo de digitar que está na tela.
#[derive(Debug, Clone, PartialEq)]
pub enum Uso {
    Recentes,
    Busca,
    IrPara,
    /// A escala do desenho, e o tamanho real de uma distância marcada.
    Escala,
    Real,
    Senha(u64),
    /// Caixa de texto nova na página.
    Escrever { pagina: usize, x: f32, y: f32 },
    /// Uma nota nova, ou o texto da anotação [indice].
    Nota { pagina: usize, x: f32, y: f32, indice: Option<usize> },
    /// Campo de formulário.
    Preencher { pagina: usize, x: f32, y: f32, varias: bool },
    /// Campo das opções de uma ferramenta.
    Ficha(Ficha),
}

pub enum Evento {
    Apertou { x: f32, y: f32, botao: i32, cliques: i32 },
    Moveu { x: f32, y: f32 },
    Soltou { x: f32, y: f32 },
    Saiu,
    Roda { x: f32, y: f32, dx: f32, dy: f32 },
    Tecla { tecla: Key, ctrl: bool, shift: bool },
    Largaram(String),
    /// O que veio da área de transferência.
    Colou(Option<Copiado>),
    Digitou,
    /// Enter ou Esc no campo de digitar.
    Terminou(bool),
    /// Tab no campo de digitar; com Shift, o campo anterior.
    Seguinte(bool),
    Fechar,
}

pub struct Area {
    pub r: R,
    pub acao: Acao,
    pub dica: &'static str,
}

pub struct Dialogo {
    pub titulo: String,
    pub texto: String,
    /// O último é o principal, que o Enter aciona.
    pub botoes: Vec<(String, Acao)>,
    pub campo: Option<Uso>,
}

pub struct Lista {
    pub x: f32,
    pub y: f32,
    /// [x] é a ponta direita da lista, e não a esquerda.
    pub direita: bool,
    /// Texto, marcado e ação. O texto vazio é uma divisão.
    pub itens: Vec<(String, bool, Acao)>,
    pub rolagem: f32,
}

pub struct Assina {
    pub tracos: Vec<Vec<(f32, f32)>>,
    pub guardada: Option<RgbImage>,
}

#[derive(Debug, Clone, PartialEq)]
enum Arraste {
    Selecao { pagina: usize, base: std::ops::Range<usize>, grao: i32 },
    Caneta { pagina: usize, pontos: Vec<(f32, f32)> },
    Forma { pagina: usize, forma: Forma, de: (f32, f32), ate: (f32, f32) },
    Tarja { pagina: usize, de: (f32, f32), ate: (f32, f32) },
    Mao { x: f32, y: f32, rolagem: (f32, f32) },
    Barra { folga: f32 },
    /// O controle de zoom.
    Zoom,
    /// Um botão da janela, que só vale quando o mouse solta em cima dele.
    Janela(Botao),
    Posta { dx: f32, dy: f32 },
    Tamanho,
    Assinatura,
    /// Uma página em Organizar.
    Folha { de: usize, x: f32, y: f32, andou: bool },
    /// Apertou para marcar um ponto; arrastar e soltar marca o outro.
    Medir { x: f32, y: f32 },
    /// Apertou sem arrastar ainda: pode virar um toque.
    Toque { x: f32, y: f32 },
}

pub struct App {
    pub tela: Tela,
    escalas: Vec<f32>,
    pub lugar: Lugar,
    pub abas: Vec<Aba>,
    pub recentes: Vec<Recente>,
    pub filtro: Option<String>,
    pub procurado: String,
    pub rolagem: f32,
    /// Altura do conteúdo rolado de Recentes, medida ao desenhar.
    pub altura: f32,
    pub pref: Preferencias,
    pub pastas: Pastas,
    pub areas: Vec<Area>,
    /// Quantas áreas são da tela de baixo; as outras estão por cima dela.
    pub base: usize,
    pub em_cima: bool,
    /// A parte da tela que uma lista rolada ocupa, enquanto ela é desenhada.
    pub corte: Option<R>,
    pub bancadas: HashMap<Qual, Bancada>,
    pub tarefa: Option<Tarefa>,
    novidades: Receiver<(Qual, Novidade)>,
    contar: Sender<(Qual, Novidade)>,
    sair_ao_parar: bool,
    /// Tamanho em bytes dos recentes que ainda existem.
    pub tamanhos: HashMap<PathBuf, u64>,
    pub mouse: (f32, f32),
    parado: Instant,
    pub foco: Option<usize>,
    pub dialogo: Option<Dialogo>,
    pub lista: Option<Lista>,
    pub assina: Option<Assina>,
    pub aviso: Option<(String, Instant)>,
    /// O grupo aberto na barra do documento.
    pub grupo: Option<Grupo>,
    pub copiadas: Option<Copiadas>,
    /// A ferramenta pediu o que está na área de transferência.
    pub colando: bool,
    pub quadro: Option<Frame>,
    pub copiado: Option<Copiado>,
    pub numera: Numeracao,
    /// As medidas se prendem nas linhas do desenho.
    pub prende: bool,
    /// De marcar, da caneta e das formas, do texto, de sublinhar e riscar, e das notas.
    pub cores: [usize; 5],
    pub espessura: f32,
    pub letra: f32,
    arraste: Option<Arraste>,
    pub uso: Option<Uso>,
    /// Onde o desenho deixou lugar para o campo de digitar, e o tamanho da letra dele.
    pub campo_em: Option<(R, f32)>,
    /// Onde fica o leitor de texto.
    pub texto_em: Option<R>,
    pub campo: Input,
    pub leitor: TextDisplay,
    pub janela: Window,
    pub fila: Fila,
    respostas: Receiver<(u64, Resposta)>,
    responder: Sender<(u64, Resposta)>,
    proximo: u64,
    saindo: bool,
    pub acabou: bool,
    /// Tema pedido pelo autoteste, no lugar do tema do Windows.
    pub escuro: Option<bool>,
    pub sujo: bool,
    cursor: Cursor,
    /// A barra de título é do programa, com os botões da janela.
    pub moldura: bool,
    /// O mouse está no botão de maximizar, que é do Windows.
    pub no_maximizar: bool,
    pub mica_pode: bool,
    /// O Mica está ligado agora.
    mica: bool,
    /// Como o Mica começa neste computador, enquanto a pessoa não escolhe.
    mica_padrao: bool,
    /// Os tons da cor de destaque do Windows.
    pub tons: Option<Tons>,
    /// O que está solto por cima da tela neste desenho.
    pub flutuam: Vec<R>,
    /// O trilho do controle de zoom.
    pub trilho: Option<R>,
    /// Este desenho passou pela janela toda, e não só por um campo.
    pub inteiro: bool,
}

/// Página, pontos no papel e se é uma tarja.
pub type Andamento = (usize, Vec<(f32, f32)>, bool);

pub type Fila = Rc<RefCell<VecDeque<Evento>>>;

/// As cores que a pessoa escolheu, com o que o Windows usa agora.
fn tema_pedido(p: &Preferencias, windows: Option<bool>, tons: Option<Tons>) -> guardado::aparencia::Tema {
    let escuro = match p.tema {
        Escolha::Claro => false,
        Escolha::Escuro => true,
        Escolha::Windows => windows.unwrap_or_else(win::escuro),
    };
    let destaque = match tons {
        Some(t) if p.destaque => Destaque::Windows(t),
        None if p.destaque => Destaque::Padrao,
        _ => Destaque::Framboesa,
    };
    tema(escuro, destaque)
}

fn agora() -> i64 {
    chrono::Local::now().timestamp()
}

/// "nome - tarjado.pdf" ao lado do original.
fn ao_lado(p: &Path, sufixo: &str) -> PathBuf {
    let n = nome(p);
    p.with_file_name(format!("{}{sufixo}.pdf", sem_extensao(&n)))
}

impl App {
    /// Monta a janela, ainda escondida.
    pub fn novo(pastas: Pastas) -> Rc<RefCell<App>> {
        // O programa faz a própria escala, para as imagens saírem nos pontos reais do monitor
        let escalas: Vec<f32> = (0..app::screen_count())
            .map(|i| {
                let e = std::env::var("DOCUMENTOS_ESCALA").ok().and_then(|v| v.parse().ok()).unwrap_or(app::screen_scale(i));
                app::set_screen_scale(i, 1.0);
                e.clamp(1.0, 4.0)
            })
            .collect();
        app::keyboard_screen_scaling(false);
        let esc = escalas.first().copied().unwrap_or(1.0);
        let pref = guardado::ler_preferencias(&pastas);
        let tons = win::tons();
        let tela = Tela::nova(esc, tema_pedido(&pref, None, tons));

        let (_, _, sw, sh) = app::screen_work_area(0);
        let (w, h) = (tela.p(pref.largura as f32).min(sw), tela.p(pref.altura as f32).min(sh - tela.p(32.0)));
        let mut janela = Window::default().with_size(w, h).with_label("Documentos");
        janela.set_pos((sw - w) / 2, tela.p(32.0) + (sh - tela.p(32.0) - h) / 2);
        janela.set_icon(crate::tela::icone_do_programa());
        let mut quadro = Frame::new(0, 0, w, h, None);
        let mut leitor = TextDisplay::new(0, 0, 10, 10, None);
        leitor.hide();
        leitor.wrap_mode(WrapMode::AtBounds, 0);
        let mut campo = Input::new(0, 0, 10, 10, None);
        campo.hide();
        campo.set_trigger(CallbackTrigger::Changed);
        janela.end();
        janela.make_resizable(true);
        janela.size_range(tela.p(720.0).min(sw), tela.p(480.0).min(sh), 0, 0);
        janela.resizable(&quadro);

        let fila: Fila = Rc::default();
        let (responder, respostas) = channel();
        let (contar, novidades) = channel();
        let recentes = guardado::ler_recentes(&pastas);
        let eu = Rc::new(RefCell::new(App {
            tela,
            escalas,
            lugar: Lugar::Recentes,
            abas: Vec::new(),
            recentes,
            filtro: None,
            procurado: String::new(),
            rolagem: 0.0,
            altura: 0.0,
            pref,
            pastas,
            areas: Vec::new(),
            base: 0,
            em_cima: false,
            corte: None,
            bancadas: HashMap::new(),
            tarefa: None,
            novidades,
            contar,
            sair_ao_parar: false,
            tamanhos: HashMap::new(),
            mouse: (-1.0, -1.0),
            parado: Instant::now(),
            foco: None,
            dialogo: None,
            lista: None,
            assina: None,
            aviso: None,
            grupo: Some(Grupo::Comentar),
            prende: true,
            copiadas: None,
            colando: false,
            quadro: Some(quadro.clone()),
            copiado: None,
            numera: Numeracao { canto: Canto { em_cima: false, lado: 2 }, formato: Formato::De, comeco: 1 },
            cores: [0, 2, 5, 3, 0],
            espessura: 2.5,
            letra: 14.0,
            arraste: None,
            uso: None,
            campo_em: None,
            texto_em: None,
            campo: campo.clone(),
            leitor,
            janela: janela.clone(),
            fila: fila.clone(),
            respostas,
            responder,
            proximo: 1,
            saindo: false,
            acabou: false,
            escuro: None,
            sujo: true,
            cursor: Cursor::Default,
            moldura: false,
            no_maximizar: false,
            mica_pode: false,
            mica: false,
            // Num computador fraco, o fundo liso pesa menos
            mica_padrao: win::memoria().is_none_or(|m| m > 6200) && std::thread::available_parallelism().map_or(1, |n| n.get()) > 2,
            tons,
            flutuam: Vec::new(),
            trilho: None,
            inteiro: false,
        }));

        let e = eu.clone();
        quadro.draw(move |_| {
            // Dentro de um diálogo do Windows o programa pode estar no meio de uma ação
            if let Ok(mut a) = e.try_borrow_mut() {
                a.pintar();
            }
        });
        let e = eu.clone();
        janela.draw(move |j| {
            // Um campo redesenhado sozinho perde a transparência do que está em volta: com o Mica, vai tudo de novo
            let campos = match e.try_borrow_mut() {
                Ok(mut a) if a.mica && !a.inteiro => {
                    a.pintar();
                    Some((a.leitor.clone(), a.campo.clone()))
                }
                _ => None,
            };
            if let Some((mut l, mut c)) = campos {
                j.draw_child(&mut l);
                j.draw_child(&mut c);
            }
            if let Ok(mut a) = e.try_borrow_mut() {
                a.pintar_por_cima();
                // O campo de uma pergunta fica por cima dela
                if a.dialogo.is_some() && a.campo.visible() {
                    let mut c = a.campo.clone();
                    drop(a);
                    c.redraw();
                    j.draw_child(&mut c);
                }
            }
            if let Ok(mut a) = e.try_borrow_mut() {
                if a.mica {
                    win::passar_vidro(app::graphics_context(), j.w(), j.h(), &a.opacas(), a.tela.tema.fundo);
                }
                a.inteiro = false;
            }
        });
        let (f, e) = (fila.clone(), eu.clone());
        quadro.handle(move |_, ev| {
            let esc = e.try_borrow().map_or(1.0, |a| a.tela.esc);
            let (x, y) = (app::event_x() as f32 / esc, app::event_y() as f32 / esc);
            let novo = match ev {
                Event::Push => Evento::Apertou { x, y, botao: app::event_button(), cliques: app::event_clicks_num() },
                Event::Drag | Event::Move | Event::Enter => Evento::Moveu { x, y },
                Event::Released => Evento::Soltou { x, y },
                Event::Leave => Evento::Saiu,
                Event::MouseWheel => {
                    // Com o FLTK, para baixo é positivo
                    Evento::Roda { x, y, dx: app::event_dx_value() as f32, dy: app::event_dy_value() as f32 }
                }
                Event::KeyDown | Event::Shortcut => {
                    // AltGr chega como Ctrl com Alt, e não é um atalho
                    let ctrl = app::is_event_ctrl() && !app::is_event_alt();
                    Evento::Tecla { tecla: app::event_key(), ctrl, shift: app::is_event_shift() }
                },
                Event::Paste if e.try_borrow().is_ok_and(|a| a.colando) => Evento::Colou(colado()),
                Event::Paste => Evento::Largaram(app::event_text()),
                // Mostra em cima de que ferramenta o arquivo vai cair
                Event::DndEnter | Event::DndDrag | Event::DndRelease => Evento::Moveu { x, y },
                Event::Focus | Event::Unfocus | Event::DndLeave => return true,
                _ => return false,
            };
            f.borrow_mut().push_back(novo);
            true
        });
        let (f, e) = (fila.clone(), eu.clone());
        eu.borrow_mut().leitor.handle(move |_, ev| {
            // Com uma lista ou pergunta por cima, o texto não recebe o mouse; senão, só o zoom e o botão direito são daqui
            let (coberto, esc) = e.try_borrow().map_or((false, 1.0), |a| (a.coberto() || a.sobre_flutuante(), a.tela.esc));
            let (x, y) = (app::event_x() as f32 / esc, app::event_y() as f32 / esc);
            let novo = match ev {
                Event::Push if coberto => Evento::Apertou { x, y, botao: app::event_button(), cliques: 0 },
                Event::Move | Event::Enter => {
                    f.borrow_mut().push_back(Evento::Moveu { x, y });
                    return coberto;
                }
                Event::MouseWheel if coberto => Evento::Roda { x, y, dx: 0.0, dy: app::event_dy_value() as f32 },
                Event::MouseWheel if app::is_event_ctrl() => Evento::Roda { x, y, dx: 0.0, dy: app::event_dy_value() as f32 },
                _ => return false,
            };
            f.borrow_mut().push_back(novo);
            true
        });
        let f = fila.clone();
        campo.set_callback(move |_| f.borrow_mut().push_back(Evento::Digitou));
        let f = fila.clone();
        campo.handle(move |c, ev| {
            if ev != Event::KeyDown {
                return false;
            }
            let varias = c.get_type::<InputType>() == InputType::Multiline;
            match app::event_key() {
                Key::Tab if !varias => f.borrow_mut().push_back(Evento::Seguinte(app::is_event_shift())),
                Key::Escape => f.borrow_mut().push_back(Evento::Terminou(false)),
                Key::Enter | Key::KPEnter if !varias || app::is_event_ctrl() => f.borrow_mut().push_back(Evento::Terminou(true)),
                _ => return false,
            }
            true
        });
        let f = fila.clone();
        janela.set_callback(move |_| f.borrow_mut().push_back(Evento::Fechar));
        eu.borrow_mut().vestir();
        eu
    }

    pub fn mostrar(&mut self) {
        self.medir_recentes();
        let (w, h) = (self.janela.w(), self.janela.h());
        self.janela.show();
        self.moldura = win::assumir_moldura(self.janela.raw_handle() as _, w, h);
        self.mica_pode = win::tem_mica(self.janela.raw_handle() as _);
        self.vestir_moldura();
        if self.pref.maximizada {
            self.janela.maximize();
        }
    }

    pub fn quer_mica(&self) -> bool {
        self.pref.mica.unwrap_or(self.mica_padrao)
    }

    /// Passa o tema e o Mica para a moldura da janela.
    fn vestir_moldura(&mut self) {
        let t = self.tela.tema;
        self.mica = win::vestir(self.janela.raw_handle() as _, t.escuro, self.mica_pode && self.quer_mica(), t.fundo);
        self.sujo = true;
    }

    /// Passa as cores do tema para os campos do FLTK.
    fn vestir(&mut self) {
        let t = self.tela.tema;
        self.janela.set_color(cor(t.fundo));
        self.campo.set_frame(FrameType::FlatBox);
        self.campo.set_color(cor(t.controle));
        self.campo.set_text_color(cor(t.texto));
        self.campo.set_cursor_color(cor(t.texto));
        self.campo.set_selection_color(cor(t.primaria));
        self.campo.set_text_font(NORMAL);
        // A barra de rolagem do leitor de texto usa a cor de fundo do FLTK
        let c = if t.escuro { 0x45u8 } else { 0xD4 };
        app::background(c, c, c);
        app::set_scheme(app::Scheme::Oxy);
        self.leitor.set_frame(FrameType::FlatBox);
        self.leitor.set_color(cor(t.cartao));
        self.leitor.set_text_color(cor(t.texto));
        self.leitor.set_cursor_color(cor(t.texto));
        self.leitor.set_selection_color(cor(t.primaria));
        self.leitor.set_text_font(FIXA);
        self.leitor.set_text_size(self.tela.p(14.0));
        self.leitor.set_linenumber_width(self.tela.p(52.0));
        self.leitor.set_linenumber_size(self.tela.p(12.0));
        self.leitor.set_linenumber_font(FIXA);
        self.leitor.set_linenumber_bgcolor(cor(t.cartao));
        self.leitor.set_linenumber_fgcolor(cor(t.apagado));
        self.leitor.set_scrollbar_size(self.tela.p(14.0));
    }

    /// Acompanha o tema e a cor de destaque do Windows e a escala do monitor em que a janela está.
    fn conferir_monitor(&mut self) {
        self.tons = win::tons();
        let tema = tema_pedido(&self.pref, self.escuro, self.tons);
        let n = self.janela.screen_num();
        if app::screen_scale(n) != 1.0 {
            app::set_screen_scale(n, 1.0);
        }
        let esc = self.escalas.get(n as usize).copied().unwrap_or(self.tela.esc);
        if tema != self.tela.tema || esc != self.tela.esc {
            self.tela.mudar(esc, tema);
            self.vestir();
            self.vestir_moldura();
            for a in self.abas.iter_mut().chain(self.bancadas.values_mut().filter_map(|b| b.folhas.as_mut())) {
                a.esquecer_desenhos();
            }
            for b in self.bancadas.values_mut() {
                b.giradas = HashMap::new();
            }
            self.sujo = true;
        }
        let agora = win::no_maximizar();
        if agora != self.no_maximizar {
            (self.no_maximizar, self.sujo) = (agora, true);
        }
        // Um clique na barra de título também fecha o menu
        if win::clicou_na_barra() && self.lista.take().is_some() {
            self.sujo = true;
        }
    }

    // ---------- Medidas ----------

    pub fn tamanho(&self) -> (f32, f32) {
        (self.janela.w() as f32 / self.tela.esc, self.janela.h() as f32 / self.tela.esc)
    }

    pub fn largura_menu(&self) -> f32 {
        let curto = match self.lugar {
            Lugar::Documento(_) => true,
            Lugar::Bancada(_) | Lugar::Ferramentas => self.tamanho().0 < 980.0,
            _ => false,
        };
        if curto { 48.0 } else { 220.0 }
    }

    /// A tela da frente rola inteira.
    pub fn rola(&self) -> bool {
        matches!(self.lugar, Lugar::Recentes | Lugar::Configuracoes | Lugar::Ferramentas)
    }

    /// O espaço entre a borda de uma tela e o que ela mostra.
    pub fn margem(&self) -> f32 {
        if self.tamanho().0 < 860.0 { 24.0 } else { 36.0 }
    }

    /// A área de conteúdo. A borda da direita e a de baixo ficam fora da janela.
    pub fn conteudo(&self) -> R {
        let ((w, h), x) = (self.tamanho(), self.largura_menu());
        r(x, BARRA, w - x + 12.0, h - BARRA + 12.0)
    }

    /// O documento mostra a linha com os comandos do grupo aberto.
    pub fn tem_opcoes(&self) -> bool {
        self.indice().is_some_and(|i| self.abas[i].fase == Fase::Pronta && self.abas[i].pdf && self.grupo.is_some())
    }

    /// A área das páginas, com o painel do lado.
    pub fn mesa(&self) -> R {
        let ((w, h), x) = (self.tamanho(), self.largura_menu() + 1.0);
        let y = BARRA + 48.0 + if self.tem_opcoes() { 44.0 } else { 0.0 };
        r(x, y, w - x, h - STATUS - y)
    }

    pub fn largura_painel(&self) -> f32 {
        match self.pref.painel {
            'm' => 140.0,
            's' => 260.0,
            _ => 0.0,
        }
    }

    pub fn vista(&self) -> R {
        let (m, p) = (self.mesa(), self.largura_painel());
        r(m.x + p, m.y, m.w - p - self.largura_lateral(), m.h)
    }

    pub fn indice(&self) -> Option<usize> {
        let Lugar::Documento(id) = self.lugar else { return None };
        self.abas.iter().position(|a| a.id == id)
    }

    pub fn aba(&mut self) -> Option<&mut Aba> {
        let i = self.indice()?;
        self.abas.get_mut(i)
    }

    /// O documento da frente, se já tem páginas.
    fn folhas(&mut self) -> Option<&mut Aba> {
        self.aba().filter(|a| a.fase == Fase::Pronta)
    }

    // ---------- Abrir e fechar ----------

    pub fn avisar(&mut self, m: impl Into<String>) {
        self.aviso = Some((m.into(), Instant::now()));
        self.sujo = true;
    }

    pub fn dizer(&mut self, titulo: &str, texto: impl Into<String>, botoes: Vec<(&str, Acao)>) {
        self.largar_campo(true);
        self.aviso = None;
        self.dialogo = Some(Dialogo {
            titulo: titulo.into(),
            texto: texto.into(),
            botoes: botoes.into_iter().map(|(t, a)| (t.to_string(), a)).collect(),
            campo: None,
        });
        self.foco = None;
        self.sujo = true;
    }

    pub fn abrir(&mut self, p: &Path) {
        let p = std::path::absolute(p).unwrap_or_else(|_| p.into());
        let mesmo = std::fs::canonicalize(&p).ok();
        if let Some(a) = self.abas.iter().find(|a| a.caminho == p || (mesmo.is_some() && std::fs::canonicalize(&a.caminho).ok() == mesmo)) {
            return self.ir(Lugar::Documento(a.id));
        }
        let mut comeco = Vec::new();
        let lido = std::fs::File::open(&p).and_then(|f| f.take(2048).read_to_end(&mut comeco));
        if p.is_dir() {
            return self.avisar("Solte um arquivo, e não uma pasta.");
        }
        if let Err(e) = lido {
            let texto = if e.kind() == std::io::ErrorKind::NotFound {
                format!("{} não está mais em {}.", nome(&p), p.parent().unwrap_or(Path::new("")).display())
            } else {
                format!("O Windows não deixou ler {}: {e}", nome(&p))
            };
            let mut b = vec![("Fechar", Acao::Voltar)];
            if self.recentes.iter().any(|r| r.caminho == p) {
                b.insert(0, ("Tirar dos recentes", Acao::TirarRecente(p.clone())));
            }
            return self.dizer("Não foi possível abrir", texto, b);
        }
        let antes = self.recentes.iter().find(|r| r.caminho == p).map_or(0, |r| r.pagina);
        let id = self.proximo;
        self.proximo += 1;
        let mut a = Aba::nova(id, p.clone(), antes);
        match tipo(&nome(&p), &comeco) {
            Tipo::Paginas => a.motor = Some(self.ligar(id, p.clone(), String::new())),
            Tipo::Texto => match ler_texto(&p) {
                Ok(b) => (a.fase, a.texto) = (Fase::Texto, Some(b)),
                Err(e) => a.fase = Fase::Erro(e.to_string()),
            },
            Tipo::Externo => a.fase = Fase::Externo,
            Tipo::Desconhecido => a.fase = Fase::Erro("O Documentos não conhece este tipo de arquivo.".into()),
        }
        if !matches!(a.fase, Fase::Erro(_)) {
            guardado::lembrar(&mut self.recentes, Recente { caminho: p, quando: agora(), pagina: antes });
            self.guardar_recentes();
        }
        self.abas.push(a);
        self.ir(Lugar::Documento(id));
    }

    fn ligar(&self, id: u64, p: PathBuf, senha: String) -> Motor {
        let s = self.responder.clone();
        Motor::abrir(p, senha, false, move |x| {
            let _ = s.send((id, x));
            app::awake();
        })
    }

    fn ir(&mut self, l: Lugar) {
        self.largar_campo(true);
        self.aviso = None;
        // Uma aba de trás com páginas muito ampliadas não fica ocupando a memória
        for a in self.abas.iter_mut().filter(|a| l != Lugar::Documento(a.id)) {
            a.detalhe = None;
            if a.folhas.values().map(|d| d.imagem.data_w() as i64 * d.imagem.data_h() as i64).sum::<i64>() > 20_000_000 {
                a.folhas.clear();
            }
        }
        self.lugar = l;
        self.dialogo = None;
        self.rolagem = 0.0;
        if let Some(b) = self.bancadas.get_mut(&Qual::Senha).filter(|_| l != Lugar::Bancada(Qual::Senha)) {
            b.esquecer_senha();
        }
        if let Lugar::Bancada(q) = l {
            self.bancadas.entry(q).or_insert_with(|| Bancada::nova(q));
        }
        self.lista = None;
        self.foco = None;
        let texto = self.aba().and_then(|a| a.texto.clone());
        if let Some(b) = texto {
            self.leitor.set_buffer(b);
        }
        let titulo = self.aba().map_or("Documentos".into(), |a| format!("{} - Documentos", a.nome()));
        self.janela.set_label(&titulo);
        if let Some(id) = self.aba().filter(|a| matches!(a.fase, Fase::Senha { .. })).map(|a| a.id) {
            self.digitar(Uso::Senha(id), "");
        }
        if l == Lugar::Recentes {
            self.medir_recentes();
        }
        self.sujo = true;
    }

    /// Lê o tamanho dos recentes em outra thread: uma pasta de rede fora do ar demora a responder.
    pub fn medir_recentes(&self) {
        let l: Vec<PathBuf> = self.recentes.iter().map(|r| r.caminho.clone()).collect();
        let s = self.responder.clone();
        let _ = std::thread::Builder::new().name("tamanhos".into()).spawn(move || {
            for p in l {
                if let Ok(m) = std::fs::metadata(&p)
                    && s.send((0, Resposta::Tamanho(p, m.len()))).is_err()
                {
                    return;
                }
            }
            app::awake();
        });
    }

    fn guardar_recentes(&mut self) {
        if let Err(e) = guardado::gravar_recentes(&self.pastas, &self.recentes) {
            eprintln!("recentes: {e}");
        }
    }

    fn guardar_preferencias(&mut self) {
        if let Err(e) = guardado::gravar_preferencias(&self.pastas, &self.pref) {
            eprintln!("preferências: {e}");
        }
    }

    /// Lembra em que página a leitura parou.
    fn lembrar_pagina(&mut self, i: usize) {
        let (v, duas) = (self.vista(), self.pref.duas);
        let a = &self.abas[i];
        if a.fase == Fase::Pronta && a.zoom > 0.0 {
            let (p, c) = (a.atual(&v, duas), a.caminho.clone());
            if let Some(r) = self.recentes.iter_mut().find(|r| r.caminho == c) {
                r.pagina = p;
            }
        }
    }

    fn tirar_aba(&mut self, id: u64) {
        let Some(i) = self.abas.iter().position(|a| a.id == id) else { return };
        self.lembrar_pagina(i);
        self.guardar_recentes();
        self.abas.remove(i);
        if self.lugar == Lugar::Documento(id) {
            let l = self.abas.get(i).or(self.abas.last()).map_or(Lugar::Recentes, |a| Lugar::Documento(a.id));
            // O leitor de texto não pode ficar com o texto de uma aba fechada
            self.leitor.set_buffer(TextBuffer::default());
            self.ir(l);
        }
        self.sujo = true;
        if self.saindo {
            self.sair();
        }
    }

    fn fechar_aba(&mut self, id: u64) {
        self.largar_campo(true);
        let Some(a) = self.abas.iter().find(|a| a.id == id) else { return };
        if !a.situacao.alterado {
            return self.tirar_aba(id);
        }
        let n = a.nome();
        self.ir(Lugar::Documento(id));
        self.dizer(
            "Salvar as mudanças?",
            format!("{n} foi mudado e ainda não foi salvo."),
            vec![("Cancelar", Acao::Voltar), ("Não salvar", Acao::Descartar(id)), ("Salvar", Acao::Confirmar)],
        );
    }

    /// Fecha as abas com mudanças uma por uma e termina o programa.
    fn sair(&mut self) {
        if let Some(t) = &self.tarefa {
            let texto = format!("{} ainda não terminou. O que já ficou pronto continua salvo.", t.qual.titulo());
            return self.dizer("Parar e sair?", texto, vec![("Continuar aqui", Acao::Voltar), ("Parar e sair", Acao::PararESair)]);
        }
        self.saindo = true;
        if let Some(id) = self.abas.iter().find(|a| a.situacao.alterado).map(|a| a.id) {
            return self.fechar_aba(id);
        }
        for i in 0..self.abas.len() {
            self.lembrar_pagina(i);
        }
        self.guardar_recentes();
        self.pref.maximizada = self.janela.maximize_active();
        if !self.pref.maximizada {
            let (w, h) = self.tamanho();
            (self.pref.largura, self.pref.altura) = (w as i32, h as i32);
        }
        self.guardar_preferencias();
        self.acabou = true;
    }

    // ---------- Campo de digitar ----------

    pub fn digitar(&mut self, uso: Uso, valor: &str) {
        self.largar_campo(true);
        self.campo.set_type(match uso {
            Uso::Senha(_) => InputType::Secret,
            Uso::Ficha(f) if f.secreta() => InputType::Secret,
            Uso::Escrever { .. } | Uso::Nota { .. } | Uso::Preencher { varias: true, .. } => InputType::Multiline,
            _ => InputType::Normal,
        });
        self.campo.set_wrap(matches!(uso, Uso::Nota { .. }));
        // Na página, o campo imita o papel
        let papel = matches!(uso, Uso::Escrever { .. } | Uso::Nota { .. } | Uso::Preencher { .. });
        let t = self.tela.tema;
        let (fundo, letra) = if let Uso::Nota { .. } = uso {
            (NOTA, 0x1B1D22)
        } else if papel {
            (0xFFFFFF, if matches!(uso, Uso::Escrever { .. }) { CORES[self.cores[2]].1 } else { 0 })
        } else {
            (t.controle, t.texto)
        };
        self.campo.set_color(cor(fundo));
        self.campo.set_text_color(cor(letra));
        self.campo.set_cursor_color(cor(letra));
        self.campo.set_value(valor);
        let _ = self.campo.set_position(valor.len() as i32);
        let _ = self.campo.set_mark(0);
        self.uso = Some(uso);
        self.campo_em = None;
        self.sujo = true;
    }

    /// Tira o campo da tela. O que foi escrito na página vale se [valer].
    pub fn largar_campo(&mut self, valer: bool) {
        let Some(u) = self.uso.take() else { return };
        let valor = self.campo.value();
        self.campo.set_value("");
        self.campo.hide();
        self.campo_em = None;
        self.sujo = true;
        if !valer {
            return;
        }
        let (c, da_nota, tamanho) = (fracoes(CORES[self.cores[2]].1), fracoes(CORES[self.cores[4]].1), self.letra);
        if let Some(a) = self.aba() {
            match u {
                Uso::Escrever { pagina, x, y } if !valor.trim().is_empty() => {
                    a.pedir(Pedido::Texto { pagina, x, y, texto: valor, cor: c, tamanho });
                }
                Uso::Nota { pagina, indice: Some(indice), .. } => {
                    if a.comentarios.iter().any(|c| (c.pagina, c.indice) == (pagina, indice) && c.texto != valor.trim()) {
                        a.pedir(Pedido::Comentar { pagina, indice, texto: valor });
                    }
                }
                Uso::Nota { pagina, x, y, indice: None } if !valor.trim().is_empty() => a.pedir(Pedido::Nota { pagina, x, y, texto: valor, cor: da_nota }),
                Uso::Preencher { pagina, x, y, .. } => a.pedir(Pedido::Preencher { pagina, x, y, valor }),
                _ => {}
            }
        }
    }

    fn digitou(&mut self) {
        let v = self.campo.value();
        match self.uso {
            Some(Uso::Recentes) => {
                self.procurado = v;
                self.rolagem = 0.0;
            }
            Some(Uso::Busca) => self.buscar(v),
            Some(Uso::Ficha(f)) => {
                if let Some(b) = self.bancada() {
                    b.escrever(f, v);
                }
            }
            _ => {}
        }
        self.sujo = true;
    }

    fn terminou(&mut self, certo: bool) {
        let v = self.campo.value();
        match self.uso.clone() {
            Some(Uso::Busca) if certo => return self.proximo_achado(if app::is_event_shift() { -1 } else { 1 }),
            Some(Uso::Busca) => return self.fechar_busca(),
            Some(Uso::Recentes) if !certo => {
                self.procurado.clear();
                self.largar_campo(false);
            }
            Some(Uso::IrPara) => {
                self.dialogo = None;
                self.largar_campo(false);
                if certo {
                    self.pagina_digitada(&v);
                }
            }
            Some(u @ (Uso::Escala | Uso::Real)) => {
                self.dialogo = None;
                self.largar_campo(false);
                match u {
                    _ if !certo => self.desistir_da_escala(),
                    Uso::Escala => self.escala_digitada(&v),
                    _ => self.real_digitado(&v),
                }
            }
            Some(Uso::Senha(id)) => {
                if !certo {
                    return self.fechar_aba(id);
                }
                self.largar_campo(false);
                if let Some(i) = self.abas.iter().position(|a| a.id == id) {
                    let m = self.ligar(id, self.abas[i].caminho.clone(), v);
                    (self.abas[i].motor, self.abas[i].fase, self.abas[i].tentou_senha) = (Some(m), Fase::Abrindo, true);
                }
            }
            _ => self.largar_campo(certo),
        }
        self.sujo = true;
    }

    fn pagina_digitada(&mut self, v: &str) {
        let n = self.aba().map_or(0, |a| a.tamanhos.len());
        match v.trim().parse::<usize>() {
            Ok(p) if (1..=n).contains(&p) => self.ir_para(p - 1),
            _ => self.avisar(format!("Digite uma página de 1 a {n}.")),
        }
    }

    pub fn ir_para(&mut self, p: usize) {
        let (v, duas) = (self.vista(), self.pref.duas);
        if let Some(a) = self.folhas() {
            a.leu();
            a.ir_para(p, &v, duas);
        }
        self.sujo = true;
    }

    // ---------- Busca ----------

    fn buscar(&mut self, texto: String) {
        let mut leitor = self.leitor.clone();
        let Some(a) = self.aba() else { return };
        a.busca.texto = texto.clone();
        a.busca.vez += 1;
        a.busca.acertos.clear();
        a.busca.atual = 0;
        if a.fase == Fase::Texto {
            leitor.set_insert_position(0);
            self.achar_no_texto(1);
        } else {
            a.busca.andando = !texto.trim().is_empty();
            a.pedir(Pedido::Buscar { vez: a.busca.vez, texto });
        }
        self.sujo = true;
    }

    /// No leitor de texto a busca anda a partir do cursor e dá a volta.
    fn achar_no_texto(&mut self, passo: isize) {
        let mut leitor = self.leitor.clone();
        let Some(a) = self.aba() else { return };
        let (t, Some(b)) = (a.busca.texto.clone(), &mut a.texto) else { return };
        b.unselect();
        if t.is_empty() {
            return;
        }
        let daqui = leitor.insert_position();
        let achado = if passo > 0 {
            b.search_forward(daqui, &t, false).or_else(|| b.search_forward(0, &t, false))
        } else {
            let antes = (daqui - t.len() as i32 - 1).max(0);
            b.search_backward(antes, &t, false).or_else(|| b.search_backward(b.length(), &t, false))
        };
        match achado {
            Some(p) => {
                let fim = p + t.len() as i32;
                b.select(p, fim);
                leitor.set_insert_position(fim);
                leitor.show_insert_position();
                a.busca.atual = 1;
            }
            None => a.busca.atual = 0,
        }
    }

    fn proximo_achado(&mut self, passo: isize) {
        let (v, duas) = (self.vista(), self.pref.duas);
        self.sujo = true;
        let Some(a) = self.aba() else { return };
        if a.fase == Fase::Texto {
            return self.achar_no_texto(passo);
        }
        let n = a.busca.acertos.len() as isize;
        if n > 0 {
            a.busca.atual = (a.busca.atual as isize + passo).rem_euclid(n) as usize;
            a.mostrar_achado(&v, duas);
        }
    }

    fn fechar_busca(&mut self) {
        self.largar_campo(false);
        if let Some(a) = self.aba() {
            let vez = a.busca.vez + 1;
            a.busca = crate::aba::Busca { vez, ..Default::default() };
            a.pedir(Pedido::Buscar { vez, texto: String::new() });
        }
        self.sujo = true;
    }

    // ---------- Ferramentas e conversor ----------

    pub fn bancada(&mut self) -> Option<&mut Bancada> {
        let Lugar::Bancada(q) = self.lugar else { return None };
        self.sujo = true;
        Some(self.bancadas.entry(q).or_insert_with(|| Bancada::nova(q)))
    }

    /// A ferramenta da frente está trabalhando.
    pub fn ocupada(&self) -> bool {
        self.tarefa.as_ref().is_some_and(|t| self.lugar == Lugar::Bancada(t.qual))
    }

    /// Abre uma ferramenta com arquivos. Uma pasta vale pelos arquivos dentro dela.
    /// Abre numa aba o PDF que acabou de ser criado.
    fn criou(&mut self, r: Result<PathBuf, Erro>) {
        match r {
            Ok(p) => {
                self.abrir(&p);
                self.avisar(format!("Criado {}", nome(&p)));
            }
            Err(e) => self.dizer("Não foi possível criar o PDF", e.to_string(), vec![("Fechar", Acao::Voltar)]),
        }
    }

    pub fn levar(&mut self, q: Qual, l: Vec<PathBuf>) {
        if q.sem_arquivo() {
            return self.avisar("Esta ferramenta começa sem um arquivo. Clique nela.");
        }
        let mut arquivos = Vec::new();
        for p in l {
            let p = std::path::absolute(&p).unwrap_or(p);
            if p.is_dir() {
                let mut dentro: Vec<PathBuf> = std::fs::read_dir(&p).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_file()).collect();
                dentro.retain(|p| q.aceita(p) && !nome(p).starts_with('.') && !matches!(nome(p).to_lowercase().as_str(), "desktop.ini" | "thumbs.db"));
                dentro.sort();
                arquivos.extend(dentro);
            } else {
                arquivos.push(p);
            }
        }
        if q.no_editor() {
            let Some(p) = arquivos.into_iter().next() else { return };
            if !q.aceita(&p) {
                return self.avisar("Aqui só entram PDFs.");
            }
            self.abrir(&p);
            if let Some(a) = self.aba() {
                a.depois = Some(q);
            }
            return self.comecar_no_editor();
        }
        self.ir(Lugar::Bancada(q));
        if self.ocupada() {
            return self.avisar("Espere terminar ou cancele antes.");
        }
        let vazia = arquivos.is_empty();
        let recado = self.bancada().and_then(|b| b.acrescentar(arquivos));
        if vazia {
            self.avisar("Não há arquivos desse tipo nesta pasta.");
        } else if let Some(m) = recado {
            self.avisar(m);
        }
        self.abrir_folhas(q);
    }

    /// Dividir e Organizar mostram as páginas do arquivo escolhido.
    fn abrir_folhas(&mut self, q: Qual) {
        let Some(p) = self.bancadas.get(&q).filter(|b| q.paginas() && b.folhas.is_none()).and_then(|b| b.itens.first()).map(|i| i.caminho.clone()) else { return };
        let id = self.proximo;
        self.proximo += 1;
        let mut a = Aba::nova(id, p.clone(), 0);
        a.motor = Some(self.ligar(id, p, String::new()));
        if let Some(b) = self.bancadas.get_mut(&q) {
            b.folhas = Some(a);
        }
    }

    fn folha_da_bancada(&mut self, q: Qual, x: Resposta) {
        let Some(b) = self.bancadas.get_mut(&q) else { return };
        let Some(a) = &mut b.folhas else { return };
        match x {
            Resposta::Abriu { tamanhos, pdf, .. } => {
                b.ordem = (0..tamanhos.len()).map(|i| (i, 0)).collect();
                (a.tamanhos, a.pdf, a.fase) = (tamanhos, pdf, Fase::Pronta);
            }
            Resposta::NaoAbriu(e) => {
                a.fase = Fase::Erro(bancada::motivo(&e));
                a.motor = None;
            }
            Resposta::Desenho { querer, versao, imagem } => a.chegou(querer, versao, imagem, false),
            _ => return,
        }
        self.sujo = true;
    }

    /// Larga na tela o que foi solto na janela.
    pub fn largaram(&mut self, l: Vec<PathBuf>) {
        if self.coberto() {
            return;
        }
        let sob = self.area_em(self.mouse.0, self.mouse.1).map(|i| self.areas[i].acao.clone());
        match (self.lugar, sob) {
            (Lugar::Ferramentas, Some(Acao::Ferramenta(q))) => self.levar(q, l),
            (Lugar::Bancada(q), _) => self.levar(q, l),
            _ => l.iter().for_each(|p| self.abrir(p)),
        }
    }

    /// Começa no editor a ferramenta que pediu o arquivo da frente.
    fn comecar_no_editor(&mut self) {
        let Some(q) = self.folhas().and_then(|a| a.depois.take()) else { return };
        match q {
            Qual::Assinar => self.agir(Acao::Assinar),
            Qual::Tarjar => {
                if self.aba().is_some_and(|a| a.ferramenta != Some(Ferramenta::Tarjar)) {
                    self.agir(Acao::Usar(Ferramenta::Tarjar));
                }
                self.avisar("Arraste sobre cada trecho e depois crie o arquivo tarjado");
            }
            Qual::Inserir => {
                self.grupo = Some(Grupo::Paginas);
                self.avisar("Escolha a página ao lado. O que for inserido entra depois dela");
            }
            Qual::Numerar | Qual::Cortar => {
                let f = if q == Qual::Numerar { Ferramenta::Numerar } else { Ferramenta::Cortar };
                self.grupo = Some(Grupo::Paginas);
                if self.aba().is_some_and(|a| a.ferramenta != Some(f)) {
                    self.agir(Acao::Usar(f));
                }
            }
            Qual::Comparar => self.agir_na_comparacao(Comparar::Escolher(0)),
            Qual::Comentar => self.grupo = Some(Grupo::Comentar),
            Qual::Medir => self.grupo = Some(Grupo::Medir),
            _ => self.avisar("Clique nos campos para preencher e salve no fim"),
        }
    }

    fn campo_seguinte(&mut self, volta: bool) {
        let Some(Uso::Ficha(f)) = self.uso else { return };
        let Some(b) = self.bancada() else { return };
        let l = b.fichas();
        let Some(i) = l.iter().position(|x| *x == f) else { return };
        let nova = l[(i + if volta { l.len() - 1 } else { 1 }) % l.len()];
        self.agir(Acao::Digitar(Uso::Ficha(nova)));
    }

    fn rolar_bancada(&mut self, x: f32, d: f32) {
        let coluna = self.coluna_das_opcoes().0;
        if matches!(self.uso, Some(Uso::Ficha(_))) && x >= coluna {
            // O campo aberto não acompanha a rolagem
            self.largar_campo(true);
        }
        let Some(b) = self.bancada() else { return };
        if x >= coluna {
            b.rolagem_opcoes = (b.rolagem_opcoes + d).clamp(0.0, b.maximo.1);
        } else {
            b.rolagem = (b.rolagem + d).clamp(0.0, b.maximo.0);
        }
    }

    /// Move a página que está sendo arrastada em Organizar.
    fn arrastar_folha(&mut self, x: f32, y: f32) -> bool {
        let Some(Arraste::Folha { x: x0, y: y0, andou, .. }) = &mut self.arraste else { return false };
        *andou |= (x - *x0).abs() + (y - *y0).abs() > 5.0;
        let h = self.tamanho().1;
        if let Some(b) = self.bancada() {
            // Perto da borda, a lista rola
            let d = if y > h - 40.0 { 16.0 } else if y < 170.0 { -16.0 } else { 0.0 };
            b.rolagem = (b.rolagem + d).clamp(0.0, b.maximo.0);
        }
        true
    }

    /// A página arrastada e a posição em que ela entraria agora.
    pub fn folha_no_ar(&self, l: &[R]) -> Option<(usize, usize)> {
        let Some(Arraste::Folha { de, andou: true, .. }) = &self.arraste else { return None };
        let (x, y) = self.mouse;
        let longe = |c: &R| ((c.cy() - y).abs() / c.h.max(1.0)).round() * 1e5 + (c.cx() - x).abs();
        let (i, c) = l.iter().enumerate().min_by(|a, b| longe(a.1).total_cmp(&longe(b.1)))?;
        Some((*de, if x > c.cx() { i + 1 } else { i }))
    }

    fn soltar_folha(&mut self, de: usize, andou: bool) {
        self.arraste = Some(Arraste::Folha { de, x: 0.0, y: 0.0, andou });
        let alvo = self.bancadas.get(&Qual::Organizar).and_then(|b| self.folha_no_ar(&b.celulas));
        self.arraste = None;
        if self.ocupada() {
            return;
        }
        let Some(b) = self.bancada() else { return };
        match alvo {
            Some((de, k)) => b.levar(de, if k > de { k - 1 } else { k }),
            None => b.mudar(Mudar::Tocar(de)),
        }
    }

    fn comecar(&mut self) {
        let Lugar::Bancada(q) = self.lugar else { return };
        if let Some(t) = &self.tarefa {
            let m = format!("Espere {} terminar.", t.qual.titulo());
            return self.avisar(m);
        }
        let Some(b) = self.bancada().filter(|b| b.pronta()) else { return };
        let l = b.caminhos();
        if let Some(a) = self.abas.iter().find(|a| l.contains(&a.caminho) && (a.situacao.alterado || q == Qual::Renomear)) {
            let (n, id) = (a.nome(), a.id);
            let (titulo, texto) = if q == Qual::Renomear {
                ("Feche o arquivo antes", format!("{n} está aberto numa aba. Feche a aba para trocar o nome dele."))
            } else {
                ("Salve o arquivo antes", format!("{n} está aberto com mudanças que ainda não foram salvas."))
            };
            return self.dizer(titulo, texto, vec![("Cancelar", Acao::Voltar), ("Ir para o arquivo", Acao::Ir(Lugar::Documento(id)))]);
        }
        let Some(b) = self.bancada() else { return };
        b.conjunto = None;
        for i in &mut b.itens {
            i.estado = Estado::Espera;
        }
        let t = b.trabalho();
        let parar = Arc::new(AtomicBool::new(false));
        let (p, s) = (parar.clone(), self.contar.clone());
        self.tarefa = Some(Tarefa { qual: q, parar, texto: "Começando".into(), feito: 0, total: 0 });
        let motores = std::env::current_exe().map(|e| e.with_file_name("motores")).unwrap_or_default();
        let r = std::thread::Builder::new().name("trabalho".into()).stack_size(32 << 20).spawn(move || {
            t.fazer(&Motores::em(&motores), &p, &|n| {
                let _ = s.send((q, n));
                app::awake();
            });
        });
        if let Err(e) = r {
            self.tarefa = None;
            self.avisar(format!("Não foi possível começar: {e}"));
        }
    }

    fn novidade(&mut self, q: Qual, n: Novidade) {
        self.sujo = true;
        let na_frente = self.lugar == Lugar::Bancada(q);
        let Some(b) = self.bancadas.get_mut(&q) else { return };
        let estado = |r: Result<(Vec<PathBuf>, String), Erro>| match r {
            Ok((l, t)) => Estado::Pronto(l, t),
            Err(Erro::Cancelado) => Estado::Espera,
            Err(e) => Estado::Falhou(bancada::motivo(&e)),
        };
        match n {
            Novidade::Passo { texto, feito, total } => {
                if let Some(t) = self.tarefa.as_mut().filter(|t| !t.parar.load(Ordering::Relaxed)) {
                    (t.texto, t.feito, t.total) = (texto, feito, total);
                }
            }
            Novidade::Comecou(i) => {
                if let Some(i) = b.itens.get_mut(i) {
                    i.estado = Estado::Andando;
                }
            }
            Novidade::Item(i, r) => {
                if let Some(i) = b.itens.get_mut(i) {
                    i.estado = estado(r);
                }
            }
            Novidade::Conjunto(r) => b.conjunto = Some(estado(r)).filter(|e| *e != Estado::Espera),
            Novidade::Renomeou(r) => {
                let (antes, agora) = (b.caminhos(), r.agora.clone());
                b.renomeou(r);
                self.recentes_mudaram(&antes, &agora);
            }
            Novidade::Comparou(l) => {
                let [antiga, nova] = b.caminhos().try_into().unwrap_or_default();
                if !na_frente {
                    // A pessoa foi fazer outra coisa, e o aviso do fim diz quantas mudanças há
                    return;
                }
                self.abrir(&nova);
                if let Some(a) = self.aba() {
                    a.comparacao = Some(Comparacao { antiga: nome(&antiga), mudancas: l, atual: None });
                    (a.rolagem_lateral, a.depois) = (0.0, Some(q));
                }
                self.comecar_no_editor();
            }
            Novidade::Previa(r) => {
                b.previa.andando = false;
                match r {
                    Ok(i) => (b.previa.imagem, b.previa.erro) = (para_tela(&i), None),
                    Err(e) => b.previa.erro = Some(bancada::motivo(&e)),
                }
            }
            Novidade::Dentro(de, l) => b.leu(&de, l),
            Novidade::Acabou => {
                let resumo = b.resumo();
                let parou = self.tarefa.take().is_some_and(|t| t.parar.load(Ordering::Relaxed));
                if self.sair_ao_parar {
                    self.sair_ao_parar = false;
                    return self.sair();
                }
                match resumo {
                    _ if parou => self.avisar("Cancelado"),
                    // As mudanças já estão na tela
                    _ if q == Qual::Comparar && self.aba().is_some_and(|a| a.comparacao.is_some()) => {}
                    Some((m, _)) if !na_frente => self.avisar(format!("{}: {m}", q.titulo())),
                    _ => {}
                }
            }
        }
    }

    /// Um arquivo renomeado continua nos recentes, com o nome novo.
    fn recentes_mudaram(&mut self, antes: &[PathBuf], agora: &[PathBuf]) {
        let mut mudou = false;
        for r in &mut self.recentes {
            if let Some(i) = antes.iter().position(|p| *p == r.caminho).filter(|i| antes[*i] != agora[*i]) {
                r.caminho = agora[i].clone();
                mudou = true;
            }
        }
        if mudou {
            self.guardar_recentes();
        }
    }

    /// Começa o que a ferramenta da frente precisa para se mostrar: dados dos arquivos e páginas.
    fn arrumar_bancada(&mut self) {
        let Lugar::Bancada(q) = self.lugar else { return };
        let (esc, h) = (self.tela.esc, self.tamanho().1);
        let Some(b) = self.bancadas.get_mut(&q) else { return };
        if b.falta_ler() && !b.lendo {
            b.lendo = true;
            let (l, s) = (b.caminhos(), self.contar.clone());
            let _ = std::thread::Builder::new().name("dentro".into()).stack_size(32 << 20).spawn(move || {
                let r = bancada::ler_dentro(&l);
                let _ = s.send((q, Novidade::Dentro(l, r)));
                app::awake();
            });
        }
        if let Some((p, o_que)) = b.falta_previa() {
            let (s, lado) = (self.contar.clone(), (h - 200.0).clamp(400.0, 1400.0) * esc);
            let feito = std::thread::Builder::new().name("prévia".into()).stack_size(32 << 20).spawn(move || {
                let r = std::panic::catch_unwind(|| nucleo::escrita::previa(&p, &o_que, lado));
                let _ = s.send((q, Novidade::Previa(r.unwrap_or(Err(Erro::Falhou("a prévia não pôde ser feita".into()))))));
                app::awake();
            });
            b.previa.andando = feito.is_ok();
        }
        if let Some(a) = b.folhas.as_mut().filter(|a| a.fase == Fase::Pronta) {
            let vistas: Vec<usize> = b.celulas.iter().enumerate().filter(|(_, c)| c.pe() > 100.0 && c.y < h + 100.0).map(|x| x.0).collect();
            let (Some(de), Some(ate)) = (vistas.first(), vistas.last()) else { return };
            // Só as páginas perto da tela ficam na memória
            let perto: Vec<usize> = b.ordem.iter().skip(de.saturating_sub(40)).take(ate - de + 81).map(|x| x.0).collect();
            if a.minis.len() > perto.len() {
                a.minis.retain(|i, _| perto.contains(i));
                b.giradas.retain(|k, _| perto.contains(&k.0));
            }
            let falta = vistas.iter().filter_map(|i| b.ordem.get(*i)).filter(|p| !a.minis.contains_key(&p.0));
            let l = falta.map(|p| Querer::Miniatura { pagina: p.0, escala: crate::oficina::escala_da_folha(a.tamanhos[p.0]) * esc }).collect();
            if let Some(m) = &a.motor {
                m.querer(l);
            }
        }
    }

    // ---------- O que chega dos documentos ----------

    /// Recebe o que as threads mandaram.
    pub fn receber(&mut self) {
        while let Ok((q, n)) = self.novidades.try_recv() {
            self.novidade(q, n);
        }
        while let Ok((id, x)) = self.respostas.try_recv() {
            if let Resposta::Tamanho(p, n) = x {
                self.tamanhos.insert(p, n);
                self.sujo = true;
                continue;
            }
            if let Some(q) = self.bancadas.iter().find(|(_, b)| b.folhas.as_ref().is_some_and(|a| a.id == id)).map(|x| *x.0) {
                self.folha_da_bancada(q, x);
                continue;
            }
            // A aba pode ter sido fechada enquanto o documento trabalhava
            if let Some(i) = self.abas.iter().position(|a| a.id == id) {
                self.resposta(i, x);
                self.sujo = true;
            }
        }
    }

    fn resposta(&mut self, i: usize, x: Resposta) {
        let (v, duas, noturno) = (self.vista(), self.pref.duas, self.pref.noturno);
        let na_frente = self.lugar == Lugar::Documento(self.abas[i].id);
        let a = &mut self.abas[i];
        let id = a.id;
        match x {
            Resposta::Abriu { tamanhos, sumario, pdf } => {
                (a.tamanhos, a.sumario, a.pdf, a.fase) = (tamanhos, sumario, pdf, Fase::Pronta);
                if na_frente {
                    self.comecar_no_editor();
                }
            }
            Resposta::NaoAbriu(Erro::Senha) => {
                a.fase = Fase::Senha { errada: a.tentou_senha };
                a.motor = None;
                if na_frente {
                    self.digitar(Uso::Senha(id), "");
                }
            }
            Resposta::NaoAbriu(e) => {
                let c = a.caminho.clone();
                a.fase = Fase::Erro(e.to_string());
                self.recentes.retain(|r| r.caminho != c);
                a.situacao = Default::default();
                a.motor = None;
            }
            Resposta::Desenho { querer, versao, imagem } => a.chegou(querer, versao, imagem, noturno),
            Resposta::Conteudo(c) => {
                a.conteudos.insert(c.pagina, c);
            }
            Resposta::Achados { vez, acertos, fim } if vez == a.busca.vez => {
                let primeiro = a.busca.acertos.is_empty() && !acertos.is_empty();
                a.busca.acertos.extend(acertos);
                a.busca.andando = !fim;
                if primeiro {
                    a.mostrar_achado(&v, duas);
                }
            }
            Resposta::Achados { .. } => {}
            Resposta::Mudou(s) => {
                if s.versao != a.situacao.versao {
                    // Uma seleção antiga pode apontar para um texto que mudou
                    (a.selecao, a.anotacao) = (None, None);
                }
                a.situacao = s;
            }
            Resposta::Folhas { tamanhos, sumario, depois, situacao } => {
                let tarjas = a.folhas_novas(tamanhos);
                (a.sumario, a.situacao) = (sumario, situacao);
                let foi = matches!(depois, Depois::Estas(_));
                match depois {
                    Depois::AsMesmas => {}
                    Depois::Nenhuma => a.escolhidas.clear(),
                    Depois::Estas(l) => (a.ancora, a.escolhidas) = (l.start, l.collect()),
                }
                // As mudanças e os achados apontavam para as páginas de antes
                a.comparacao = None;
                a.busca = crate::aba::Busca { vez: a.busca.vez + 1, ..Default::default() };
                let vai = a.escolhidas.first().copied().filter(|_| foi);
                if na_frente {
                    self.arraste = None;
                    if self.uso == Some(Uso::Busca) {
                        self.largar_campo(false);
                    }
                    let mesa = self.mesa();
                    if let (Some(p), Some(a)) = (vai, self.aba()) {
                        a.ir_para(p, &v, duas);
                        a.mostrar_mini(p, &mesa);
                    }
                    let painel = self.pref.painel;
                    if let Some(a) = self.aba() {
                        a.rolagem_painel = a.rolagem_painel.clamp(0.0, (a.altura_painel(painel) - mesa.h).max(0.0));
                    }
                }
                if tarjas {
                    self.avisar("As páginas mudaram. Marque de novo os trechos a tarjar.");
                }
            }
            Resposta::Comentarios(l) => {
                // Um documento que já chega comentado abre com a lista; depois disso, só a pessoa mexe nela
                a.lateral |= a.situacao.versao == 0;
                a.comentarios = l;
            }
            Resposta::Medidas(l) => {
                // As mesmas medidas em outra escala: alguém desfez ou refez a troca
                let trocou = l.len() == a.medidas.len() && l.iter().zip(&a.medidas).any(|(n, v)| n.escala != v.escala);
                let delas = l.last().map(|m| m.escala);
                a.escala = if trocou { delas } else { a.escala.or(delas) };
                a.medidas = l;
            }
            Resposta::Linhas(p, l) => {
                a.linhas.insert(p, Some(l));
            }
            Resposta::Copiou { folhas, paginas, cortar } => self.copiou(id, folhas, paginas, cortar),
            Resposta::Extraiu(Ok(p)) => self.avisar(format!("Criado {}. O original não mudou.", nome(&p))),
            Resposta::Extraiu(Err(e)) => self.dizer("Não foi possível criar o arquivo", e.to_string(), vec![("Fechar", Acao::Voltar)]),
            Resposta::Tocado { pagina, x, y, o_que } if na_frente => self.tocado(pagina, x, y, o_que),
            Resposta::Tocado { .. } => {}
            Resposta::Salvou(p) => {
                let fechar = std::mem::take(&mut a.fechar_ao_salvar);
                let novo = a.caminho != p;
                a.caminho = p.clone();
                if novo {
                    guardado::lembrar(&mut self.recentes, Recente { caminho: p.clone(), quando: agora(), pagina: 0 });
                    self.guardar_recentes();
                    if na_frente {
                        self.janela.set_label(&format!("{} - Documentos", nome(&p)));
                    }
                }
                if fechar {
                    return self.tirar_aba(id);
                }
                self.avisar(format!("Salvo em {}", nome(&p)));
            }
            Resposta::MudouNoDisco => {
                self.dizer(
                    "O arquivo mudou",
                    "Outro programa mudou este arquivo depois que ele foi aberto aqui. Salvar por cima apaga o que o outro programa fez.",
                    vec![("Cancelar", Acao::Voltar), ("Salvar por cima", Acao::SalvarPorCima), ("Salvar como", Acao::SalvarComo)],
                );
            }
            Resposta::NaoSalvou(e) => {
                a.fechar_ao_salvar = false;
                self.saindo = false;
                self.dizer(
                    "Não foi possível salvar",
                    format!("{e}\nO arquivo pode estar aberto em outro programa, ou a pasta não aceita gravação. O original não mudou."),
                    vec![("Cancelar", Acao::Voltar), ("Salvar como", Acao::SalvarComo)],
                );
            }
            Resposta::Tarjou(Ok(p)) => {
                a.tarjas.clear();
                a.ferramenta = None;
                self.abrir(&p);
                self.avisar(format!("Criado {}. O original não mudou.", nome(&p)));
            }
            Resposta::Tarjou(Err(e)) => self.dizer(
                "Não foi possível criar o arquivo",
                e.to_string(),
                vec![("Cancelar", Acao::Voltar), ("Escolher outra pasta", Acao::TarjarEm)],
            ),
            Resposta::Falhou(e) => self.avisar(e.to_string()),
            Resposta::Tamanho(..) => {}
        }
    }

    fn tocado(&mut self, pagina: usize, x: f32, y: f32, o_que: Tocado) {
        match o_que {
            Tocado::Nada | Tocado::Campo(Campo::Alternado) => {}
            Tocado::Campo(Campo::Texto { valor, multilinha }) => self.digitar(Uso::Preencher { pagina, x, y, varias: multilinha }, &valor),
            Tocado::Campo(Campo::Escolha { opcoes, valor }) => {
                let itens = opcoes.into_iter().map(|o| (o.clone(), o == valor, Acao::Opcao { pagina, x, y, valor: o })).collect();
                self.lista = Some(Lista { x: self.mouse.0, y: self.mouse.1, direita: false, itens, rolagem: 0.0 });
            }
            Tocado::Anotacao { indice, area } => {
                if let Some(a) = self.aba() {
                    a.anotacao = Some((pagina, indice, r(area[0], area[1], area[2] - area[0], area[3] - area[1])));
                }
            }
        }
    }

    // ---------- Mouse ----------

    /// A área clicável sob o mouse. A última desenhada fica por cima.
    pub fn area_em(&self, x: f32, y: f32) -> Option<usize> {
        let de = self.areas.len() - self.vivas().len();
        self.vivas().iter().rposition(|a| a.r.tem(x, y)).map(|i| i + de)
    }

    /// As áreas que recebem cliques: com algo por cima, só as de cima.
    pub fn vivas(&self) -> &[Area] {
        &self.areas[if self.coberto() { self.base.min(self.areas.len()) } else { 0 }..]
    }

    /// As áreas por onde o Tab anda. Os botões da janela ficam de fora, como em todo programa.
    pub fn focaveis(&self) -> impl Iterator<Item = &Area> {
        self.vivas().iter().filter(|a| !matches!(a.acao, Acao::Nada | Acao::Janela(_)))
    }

    /// Abre uma lista embaixo do botão que faz [acao], alinhada com a direita dele.
    pub fn abrir_lista(&mut self, acao: &Acao, itens: Vec<(String, bool, Acao)>) {
        let (x, y) = self.areas.iter().rfind(|a| a.acao == *acao).map_or(self.mouse, |a| (a.r.dir(), a.r.pe() + 4.0));
        // Pelo teclado, a lista já abre com um item marcado
        self.foco = self.foco.map(|_| 0);
        self.lista = Some(Lista { x, y, direita: true, itens, rolagem: 0.0 });
    }

    fn sobre_flutuante(&self) -> bool {
        self.areas[self.base.min(self.areas.len())..].iter().any(|a| a.r.tem(self.mouse.0, self.mouse.1))
    }

    pub fn para_a_frente(&mut self) {
        // Mostrar de novo tira a janela da barra de tarefas
        self.janela.show();
        win::para_a_frente(self.janela.raw_handle() as _);
    }

    pub fn zoom_do_texto(&self) -> i32 {
        (self.leitor.text_size() as f32 * 100.0 / self.tela.p(14.0) as f32).round() as i32
    }

    /// Algo por cima de tudo está aberto.
    pub fn coberto(&self) -> bool {
        self.dialogo.is_some() || self.assina.is_some() || self.lista.is_some()
    }

    fn apertou(&mut self, x: f32, y: f32, botao: i32, cliques: i32) -> Option<Acao> {
        self.foco = None;
        self.mouse = (x, y);
        self.sujo = true;
        if botao == 3
            && self.lugar == Lugar::Recentes
            && !self.coberto()
            && let Some(Acao::Abrir(p)) = self.area_em(x, y).map(|i| self.areas[i].acao.clone())
        {
            let itens = vec![
                ("Abrir".to_string(), false, Acao::Abrir(p.clone())),
                ("Abrir a pasta do arquivo".into(), false, Acao::PastaDe(p.clone())),
                ("Converter…".into(), false, Acao::Levar(Qual::Converter, p.clone())),
                ("Tirar dos recentes".into(), false, Acao::TirarRecente(p)),
            ];
            self.lista = Some(Lista { x, y, direita: false, itens, rolagem: 0.0 });
            return None;
        }
        if botao == 3
            && !self.coberto()
            && let Some(Acao::Folha(Folha::Escolher(p))) = self.area_em(x, y).map(|i| self.areas[i].acao.clone())
        {
            self.largar_campo(true);
            self.menu_das_folhas(p, x, y);
            return None;
        }
        // O botão do meio fecha a aba, como no navegador
        if botao == 2
            && !self.coberto()
            && let Some(Acao::Ir(Lugar::Documento(id))) = self.area_em(x, y).map(|i| self.areas[i].acao.clone())
        {
            return Some(Acao::FecharAba(id));
        }
        if botao == 1 && !self.coberto() && self.no_trilho(x, y) {
            self.largar_campo(true);
            self.arraste = Some(Arraste::Zoom);
            self.moveu(x, y);
            return None;
        }
        if botao == 1
            && let Some(i) = self.area_em(x, y)
        {
            let acao = self.areas[i].acao.clone();
            // Nos papéis de desenhar, a área só segura o clique
            if acao != Acao::Nada {
                if !matches!(acao, Acao::Digitar(_) | Acao::Letra(_) | Acao::PorCor(_) | Acao::Proximo(_) | Acao::Confirmar) {
                    self.largar_campo(true);
                }
                if let (Lugar::Bancada(Qual::Organizar), Acao::Mudar(Mudar::Tocar(de))) = (self.lugar, &acao) {
                    self.arraste = Some(Arraste::Folha { de: *de, x, y, andou: false });
                    return None;
                }
                if let Acao::Folha(Folha::Escolher(p)) = acao {
                    let f = if app::is_event_ctrl() { Folha::Somar(p) } else if app::is_event_shift() { Folha::Ate(p) } else { Folha::Escolher(p) };
                    return Some(Acao::Folha(f));
                }
                if let Acao::Janela(b) = acao {
                    self.arraste = Some(Arraste::Janela(b));
                    return None;
                }
                return Some(acao);
            }
            if self.areas[i].dica != "papel" {
                return None;
            }
        }
        if let Some(a) = &mut self.assina {
            let p = self.areas.iter().find(|a| a.acao == Acao::Nada && a.dica == "papel").map(|a| a.r)?;
            if p.tem(x, y) {
                a.tracos.push(vec![(x - p.x, y - p.y)]);
                self.arraste = Some(Arraste::Assinatura);
            }
            return None;
        }
        if self.lista.take().is_some() || self.dialogo.is_some() {
            return None;
        }
        // Clicar fora termina de escrever
        if self.uso.is_some() && self.uso != Some(Uso::Busca) {
            let escrevendo = matches!(self.uso, Some(Uso::Escrever { .. } | Uso::Nota { .. } | Uso::Preencher { .. }));
            if !matches!(self.uso, Some(Uso::Senha(_))) {
                self.largar_campo(true);
            }
            if escrevendo {
                return None;
            }
        }
        let _ = self.janela.child(0).map(|mut q| q.take_focus());
        let (v, duas) = (self.vista(), self.pref.duas);
        let (escura, letra) = (self.barra_de_rolagem(), self.letra);
        let a = self.folhas()?;
        if !v.tem(x, y) {
            return None;
        }
        if let Some(b) = escura
            && x > v.dir() - 16.0
        {
            self.arraste = Some(Arraste::Barra { folga: if b.tem(b.cx(), y) { y - b.y } else { b.h / 2.0 } });
            self.moveu(x, y);
            return None;
        }
        a.anotacao = None;
        if botao == 2 {
            self.arraste = Some(Arraste::Mao { x, y, rolagem: a.rolagem });
            return None;
        }
        if let Some(p) = &a.posta {
            let q = a.visiveis(&v, duas).into_iter().find(|q| q.0 == p.pagina)?.1;
            let t = a.na_tela(&q, p.area);
            if r(t.dir() - 12.0, t.pe() - 12.0, 24.0, 24.0).tem(x, y) {
                self.arraste = Some(Arraste::Tamanho);
            } else if t.tem(x, y) {
                self.arraste = Some(Arraste::Posta { dx: x - t.x, dy: y - t.y });
            }
            return None;
        }
        let Some((i, q)) = a.pagina_em(x, y, &v, duas) else {
            a.selecao = None;
            return None;
        };
        let (px, py) = a.no_papel(&q, x, y);
        if botao == 3 {
            let mut itens = vec![("Selecionar tudo".to_string(), false, Acao::Tudo)];
            if a.selecao.is_some() {
                itens.insert(0, ("Copiar".into(), false, Acao::Copiar));
            }
            self.lista = Some(Lista { x, y, direita: false, itens, rolagem: 0.0 });
            return None;
        }
        match a.ferramenta {
            Some(Ferramenta::Caneta) => self.arraste = Some(Arraste::Caneta { pagina: i, pontos: vec![(px, py)] }),
            Some(Ferramenta::Texto) => self.digitar(Uso::Escrever { pagina: i, x: px, y: (py - letra * 0.7).max(0.0) }, ""),
            Some(Ferramenta::Nota) => self.digitar(Uso::Nota { pagina: i, x: px, y: py, indice: None }, ""),
            Some(Ferramenta::Forma(forma)) => self.arraste = Some(Arraste::Forma { pagina: i, forma, de: (px, py), ate: (px, py) }),
            Some(Ferramenta::Numerar) => {}
            Some(Ferramenta::Medir(_)) => {
                self.arraste = Some(Arraste::Medir { x, y });
                self.marcar_ponto(x, y, cliques);
            }
            Some(Ferramenta::Cortar) => {
                a.corte = None;
                self.arraste = Some(Arraste::Tarja { pagina: i, de: (px, py), ate: (px, py) });
            }
            Some(Ferramenta::Tarjar) => {
                if let Some(k) = a.tarjas.iter().rposition(|(p, t)| *p == i && t.tem(px, py)) {
                    a.tarjas.remove(k);
                } else {
                    self.arraste = Some(Arraste::Tarja { pagina: i, de: (px, py), ate: (px, py) });
                }
            }
            f => {
                let c = a.conteudos.get(&i);
                let texto = c.map(|c| &c.texto).filter(|t| f.is_some() || t.sobre_texto(px, py, 4.0));
                let base = texto.and_then(|t| match cliques {
                    0 => t.posicao(px, py).map(|p| p..p),
                    1 => t.palavra(px, py),
                    _ => t.posicao(px, py).map(|p| t.paragrafo(p.min(t.letras.len().saturating_sub(1)))),
                });
                a.selecao = base.clone().filter(|b| !b.is_empty()).map(|b| (i, b));
                self.arraste = Some(match base {
                    Some(b) if cliques > 0 || f.is_some() => Arraste::Selecao { pagina: i, base: b, grao: cliques },
                    _ => Arraste::Toque { x, y },
                });
            }
        }
        None
    }

    fn no_trilho(&self, x: f32, y: f32) -> bool {
        self.trilho.is_some_and(|t| r(t.x - 8.0, t.cy() - 12.0, t.w + 16.0, 24.0).tem(x, y))
    }

    fn moveu(&mut self, x: f32, y: f32) {
        let antes = self.area_em(self.mouse.0, self.mouse.1);
        self.mouse = (x, y);
        self.parado = Instant::now();
        if self.arrastar_folha(x, y) {
            return;
        }
        let agora = self.area_em(x, y);
        if antes != agora {
            self.sujo = true;
        }
        let (v, duas) = (self.vista(), self.pref.duas);
        if matches!(self.arraste, None | Some(Arraste::Medir { .. })) && self.folhas().is_some_and(|a| matches!(a.ferramenta, Some(Ferramenta::Medir(_)))) {
            self.apontar(x, y);
        }
        if self.arraste.is_none() {
            return self.escolher_cursor(agora);
        }
        self.sujo = true;
        if let Some(Arraste::Janela(_)) = self.arraste {
            return;
        }
        let mut arraste = self.arraste.take();
        let barra = self.barra_de_rolagem();
        let papel = self.areas.iter().find(|a| a.dica == "papel").map(|a| a.r);
        if let (Some(Arraste::Assinatura), Some(a), Some(p)) = (&arraste, &mut self.assina, papel) {
            if let Some(t) = a.tracos.last_mut() {
                t.push(((x - p.x).clamp(0.0, p.w), (y - p.y).clamp(0.0, p.h)));
            }
            self.arraste = arraste;
            return;
        }
        let trilho = self.trilho;
        let Some(a) = self.folhas() else { return };
        // Chegar perto da borda rola a página
        if matches!(arraste, Some(Arraste::Selecao { .. } | Arraste::Tarja { .. })) {
            a.rolagem.1 += if y > v.pe() - 14.0 { 14.0 } else if y < v.y + 14.0 { -14.0 } else { 0.0 };
            a.limitar(&v, duas);
        }
        let lugar = |a: &Aba, i: usize| {
            let q = a.disposicao(&v, duas).0[i];
            r(q.x + v.x - a.rolagem.0, q.y + v.y - a.rolagem.1, q.w, q.h)
        };
        // Passou da folga de um clique tremido: é um arraste
        if let Some(Arraste::Toque { x: tx, y: ty }) = arraste
            && (x - tx).abs() + (y - ty).abs() > 4.0
            && let Some((i, q)) = a.pagina_em(tx, ty, &v, duas)
        {
            let (px, py) = a.no_papel(&q, tx, ty);
            if let Some(p) = a.conteudos.get(&i).and_then(|c| c.texto.posicao(px, py)) {
                arraste = Some(Arraste::Selecao { pagina: i, base: p..p, grao: 0 });
            }
        }
        match &mut arraste {
            Some(Arraste::Selecao { pagina, base, grao }) => {
                let q = lugar(a, *pagina);
                let (px, py) = a.no_papel(&q, x, y);
                if let Some(t) = a.conteudos.get(pagina).map(|c| &c.texto)
                    && let Some(p) = t.posicao(px, py)
                {
                    let ate = match grao {
                        0 => p..p,
                        1 => t.palavra(px, py).unwrap_or(p..p),
                        _ => t.paragrafo(p.min(t.letras.len().saturating_sub(1))),
                    };
                    let s = base.start.min(ate.start)..base.end.max(ate.end);
                    a.selecao = (!s.is_empty()).then_some((*pagina, s));
                }
            }
            Some(Arraste::Caneta { pagina, pontos }) => {
                let q = lugar(a, *pagina);
                let p = a.no_papel(&q, x.clamp(q.x, q.dir()), y.clamp(q.y, q.pe()));
                pontos.push(p);
            }
            Some(Arraste::Forma { pagina, forma, de, ate }) => {
                let q = lugar(a, *pagina);
                let p = a.no_papel(&q, x.clamp(q.x, q.dir()), y.clamp(q.y, q.pe()));
                *ate = if app::is_event_shift() { regular(*forma, *de, p) } else { p };
            }
            Some(Arraste::Tarja { pagina, ate, .. }) => {
                let q = lugar(a, *pagina);
                *ate = a.no_papel(&q, x.clamp(q.x, q.dir()), y.clamp(q.y, q.pe()));
            }
            Some(Arraste::Mao { x: x0, y: y0, rolagem }) => {
                a.leu();
                a.rolagem = (rolagem.0 + *x0 - x, rolagem.1 + *y0 - y);
                a.limitar(&v, duas);
            }
            Some(Arraste::Barra { folga }) => {
                if let Some(b) = barra {
                    a.leu();
                    let (_, _, h) = a.disposicao(&v, duas);
                    a.rolagem.1 = (y - *folga - v.y) / (v.h - b.h).max(1.0) * (h - v.h);
                    a.limitar(&v, duas);
                }
            }
            Some(Arraste::Zoom) => {
                if let Some(t) = trilho {
                    let k = (x - t.x) / t.w;
                    // O meio do trilho é 100%, e segura o controle quando ele passa perto
                    a.mudar_zoom(if (k - 0.5).abs() < 0.03 { 1.0 } else { para_zoom(k) }, &v, duas, v.cx(), v.y + v.h * 0.35);
                }
            }
            Some(Arraste::Posta { dx, dy }) => {
                let k = a.zoom * PONTO;
                // A assinatura pode ir para outra página
                let alvo = a.pagina_em(x, y, &v, duas);
                if let Some(p) = &mut a.posta {
                    if let Some((i, _)) = alvo {
                        p.pagina = i;
                    }
                    let i = p.pagina;
                    let (w, h) = a.tamanhos[i];
                    let (pw, ph) = (p.area.w, p.area.h);
                    let q = lugar(a, i);
                    if let Some(p) = &mut a.posta {
                        p.area.x = ((x - *dx - q.x) / k).clamp(0.0, (w - pw).max(0.0));
                        p.area.y = ((y - *dy - q.y) / k).clamp(0.0, (h - ph).max(0.0));
                    }
                }
            }
            Some(Arraste::Tamanho) => {
                let Some(i) = a.posta.as_ref().map(|p| p.pagina) else { return };
                let (q, (w, h)) = (lugar(a, i), a.tamanhos[i]);
                let px = a.no_papel(&q, x, y).0;
                if let Some(p) = &mut a.posta {
                    let forma = p.area.h / p.area.w;
                    p.area.w = (px - p.area.x).clamp(20.0, (w - p.area.x).min((h - p.area.y) / forma).max(20.0));
                    p.area.h = p.area.w * forma;
                }
            }
            _ => {}
        }
        self.arraste = arraste;
    }

    /// O botão da janela que o mouse apertou, se ele soltou em cima do mesmo.
    pub fn botao_solto(&self, x: f32, y: f32) -> Option<Acao> {
        let Some(Arraste::Janela(b)) = self.arraste else { return None };
        self.area_em(x, y).map(|i| self.areas[i].acao.clone()).filter(|a| *a == Acao::Janela(b))
    }

    fn soltou(&mut self, x: f32, y: f32) {
        let Some(arraste) = self.arraste.take() else { return };
        self.sujo = true;
        if let Arraste::Folha { de, andou, .. } = arraste {
            return self.soltar_folha(de, andou);
        }
        let (v, duas) = (self.vista(), self.pref.duas);
        let (caneta, espessura) = (fracoes(CORES[self.cores[1]].1), self.espessura);
        let cores = self.cores;
        if let Arraste::Medir { x: x0, y: y0 } = arraste {
            let comecou = self.folhas().is_some_and(|a| a.ferramenta == Some(Ferramenta::Medir(nucleo::medidas::Tipo::Distancia)) && a.medindo.pontos.is_some());
            if comecou && (x - x0).hypot(y - y0) > 12.0 {
                self.marcar_ponto(x, y, 0);
            }
            return;
        }
        let Some(a) = self.folhas() else { return };
        match arraste {
            Arraste::Selecao { .. } if a.ferramenta.is_some() => {
                let traco = match a.ferramenta {
                    Some(Ferramenta::Sublinhar) => Traco::Sublinhar,
                    Some(Ferramenta::Riscar) => Traco::Riscar,
                    _ => Traco::Marcar,
                };
                let cor = fracoes(CORES[cores[App::cor_da(a.ferramenta)]].1);
                if let Some((p, s)) = a.selecao.take()
                    && let Some(c) = a.conteudos.get(&p)
                {
                    a.pedir(Pedido::Marcar { traco, pagina: p, faixas: c.texto.faixas(s), cor });
                }
            }
            Arraste::Caneta { pagina, mut pontos } => {
                if pontos.len() == 1 {
                    // Um ponto só também é um desenho
                    pontos.push((pontos[0].0 + 0.1, pontos[0].1));
                }
                a.pedir(Pedido::Tinta { pagina, traco: pontos, cor: caneta, espessura });
            }
            Arraste::Forma { pagina, forma, de, ate } => {
                // Um clique sem arrastar não desenha nada
                if (de.0 - ate.0).hypot(de.1 - ate.1) > 3.0 {
                    a.pedir(Pedido::Forma { pagina, forma, de, ate, cor: caneta, espessura });
                }
            }
            Arraste::Tarja { pagina, de, ate } => {
                let t = r(de.0.min(ate.0), de.1.min(ate.1), (de.0 - ate.0).abs(), (de.1 - ate.1).abs());
                if a.ferramenta == Some(Ferramenta::Cortar) {
                    a.corte = (t.w > 36.0 && t.h > 36.0).then_some((pagina, t));
                } else if t.w > 2.0 && t.h > 2.0 {
                    a.tarjas.push((pagina, t));
                }
            }
            Arraste::Toque { .. } => {
                let Some((i, q)) = a.pagina_em(x, y, &v, duas) else { return };
                let (px, py) = a.no_papel(&q, x, y);
                let link = a.conteudos.get(&i).and_then(|c| c.links.iter().find(|(l, _)| px >= l[0] && px <= l[2] && py >= l[1] && py <= l[3]));
                match link.map(|l| l.1.clone()) {
                    Some(Destino::Pagina(p)) => self.ir_para(p),
                    Some(Destino::Fora(u)) => {
                        if !win::abrir_fora(u.as_ref()) {
                            self.avisar(format!("Não foi possível abrir {u}"));
                        }
                    }
                    None => a.pedir(Pedido::Tocar { pagina: i, x: px, y: py }),
                }
            }
            _ => {}
        }
    }

    fn escolher_cursor(&mut self, area: Option<usize>) {
        let (x, y) = self.mouse;
        let (v, duas) = (self.vista(), self.pref.duas);
        let c = match area.map(|i| &self.areas[i].acao) {
            Some(Acao::Digitar(_)) => Cursor::Insert,
            // A mão é só dos links do documento, como no resto do Windows
            Some(_) => Cursor::Default,
            None if self.coberto() || !v.tem(x, y) => Cursor::Default,
            None => match self.folhas() {
                None => Cursor::Default,
                Some(a) => match (a.pagina_em(x, y, &v, duas), a.ferramenta) {
                    _ if a.posta.is_some() => Cursor::Move,
                    (None, _) => Cursor::Default,
                    (Some(_), Some(Ferramenta::Caneta | Ferramenta::Tarjar | Ferramenta::Cortar | Ferramenta::Medir(_) | Ferramenta::Forma(_) | Ferramenta::Nota)) => Cursor::Cross,
                    (Some(_), Some(Ferramenta::Texto)) => Cursor::Insert,
                    (Some(_), Some(Ferramenta::Numerar)) => Cursor::Default,
                    (Some((i, q)), _) => {
                        let (px, py) = a.no_papel(&q, x, y);
                        let em = |l: &[f32; 4]| px >= l[0] && px <= l[2] && py >= l[1] && py <= l[3];
                        match a.conteudos.get(&i) {
                            Some(c) if c.links.iter().any(|l| em(&l.0)) || c.campos.iter().any(em) => Cursor::Hand,
                            Some(c) if c.texto.sobre_texto(px, py, 4.0) => Cursor::Insert,
                            _ => Cursor::Default,
                        }
                    }
                },
            },
        };
        if c != self.cursor {
            self.cursor = c;
            self.janela.set_cursor(c);
        }
    }

    fn roda(&mut self, x: f32, y: f32, dx: f32, dy: f32) {
        self.sujo = true;
        if let Some(l) = &mut self.lista {
            l.rolagem = (l.rolagem + dy * 60.0).max(0.0);
        }
        if self.coberto() {
            return;
        }
        if self.aba().is_some_and(|a| a.fase == Fase::Texto) {
            return self.agir(Acao::Zoom(if dy < 0.0 { 1.1 } else { 0.9 }));
        }
        let (v, m, duas, painel) = (self.vista(), self.mesa(), self.pref.duas, self.pref.painel);
        let ctrl = app::is_event_ctrl();
        let (dx, dy) = if app::is_event_shift() && dx == 0.0 { (dy, 0.0) } else { (dx, dy) };
        if let Lugar::Bancada(_) = self.lugar {
            return self.rolar_bancada(x, dy * 60.0);
        }
        if self.rola() {
            let max = (self.altura - self.tamanho().1).max(0.0);
            self.rolagem = (self.rolagem + dy * 60.0).clamp(0.0, max);
            return;
        }
        let Some(a) = self.folhas() else { return };
        if ctrl {
            return a.mudar_zoom(a.zoom * 1.15f32.powf(-dy), &v, duas, x, y);
        }
        if m.tem(x, y) && x < v.x {
            let max = (a.altura_painel(painel) - m.h).max(0.0);
            a.rolagem_painel = (a.rolagem_painel + dy * 60.0).clamp(0.0, max);
            return;
        }
        if m.tem(x, y) && x >= v.dir() {
            let max = self.indice().map_or(0.0, |i| (self.altura_lateral(i) - m.h).max(0.0));
            if let Some(a) = self.aba() {
                a.rolagem_lateral = (a.rolagem_lateral + dy * 60.0).clamp(0.0, max);
            }
            return;
        }
        // O campo aberto na página não acompanha a rolagem
        if self.uso.as_ref().is_some_and(|u| matches!(u, Uso::Escrever { .. } | Uso::Nota { .. } | Uso::Preencher { .. })) {
            self.largar_campo(true);
        }
        let Some(a) = self.folhas() else { return };
        a.leu();
        a.rolagem.0 += dx * 60.0;
        a.rolagem.1 += dy * 60.0;
        a.limitar(&v, duas);
        self.escolher_cursor(None);
    }

    /// A parte móvel da barra de rolagem, se o documento não cabe na tela.
    pub fn barra_de_rolagem(&mut self) -> Option<R> {
        let (v, duas) = (self.vista(), self.pref.duas);
        let a = self.folhas()?;
        let (_, _, h) = a.disposicao(&v, duas);
        if h <= v.h {
            return None;
        }
        let t = (v.h * v.h / h).max(36.0);
        Some(r(v.dir() - 12.0, v.y + 4.0 + (a.rolagem.1.max(0.0) / (h - v.h)) * (v.h - t - 8.0), 8.0, t))
    }

    /// O traço da caneta ou a tarja que está sendo feita, para o desenho mostrar.
    pub fn em_andamento(&self) -> Option<Andamento> {
        match &self.arraste {
            Some(Arraste::Caneta { pagina, pontos }) => Some((*pagina, pontos.clone(), false)),
            Some(Arraste::Forma { pagina, forma, de, ate }) => Some((*pagina, contorno(*forma, *de, *ate, self.espessura), false)),
            Some(Arraste::Tarja { pagina, de, ate }) => Some((*pagina, vec![*de, *ate], true)),
            _ => None,
        }
    }

    /// A dica do botão em que o mouse parou.
    pub fn dica(&self) -> Option<(&'static str, R)> {
        let a = &self.areas[self.area_em(self.mouse.0, self.mouse.1)?];
        (!a.dica.is_empty() && a.dica != "papel" && self.parado.elapsed() > Duration::from_millis(500)).then_some((a.dica, a.r))
    }

    // ---------- Teclado ----------

    fn tecla(&mut self, k: Key, ctrl: bool, shift: bool) -> Option<Acao> {
        self.sujo = true;
        let letra = k.to_char().map(|c| c.to_ascii_lowercase());
        // As teclas do teclado numérico têm a letra somada a 0xff80
        let numerico = (0xff80..0xffbe).contains(&k.bits()).then(|| (k.bits() - 0xff80) as u8 as char);
        let na_lista = self.lista.is_some() && matches!(k, Key::Up | Key::Down);
        if (k == Key::Tab || na_lista) && !ctrl {
            let shift = shift || k == Key::Up;
            let n = self.focaveis().count();
            if n > 0 {
                let passo = if shift { n - 1 } else { 1 };
                self.foco = Some(self.foco.map_or(if shift { n - 1 } else { 0 }, |f| (f + passo) % n));
            }
            return None;
        }
        if let (Some(f), Key::Enter | Key::KPEnter) = (self.foco, k) {
            return self.focaveis().nth(f).map(|a| a.acao.clone());
        }
        if k == Key::Escape {
            return Some(Acao::Voltar);
        }
        if self.coberto() {
            return matches!(k, Key::Enter | Key::KPEnter)
                .then(|| self.dialogo.as_ref().and_then(|d| d.botoes.last()).map(|b| if b.1 == Acao::Confirmar { Acao::Confirmar } else { b.1.clone() }))
                .flatten();
        }
        if ctrl {
            if k == Key::Tab || matches!(k, Key::PageDown | Key::PageUp) {
                let volta = shift || k == Key::PageUp;
                let n = self.abas.len();
                let i = match self.indice() {
                    Some(i) if volta => (i + n - 1) % n,
                    Some(i) => (i + 1) % n,
                    None if n > 0 => 0,
                    None => return None,
                };
                return Some(Acao::Ir(Lugar::Documento(self.abas[i].id)));
            }
            let doc = self.indice().map(|i| &self.abas[i]);
            // Com páginas escolhidas nas miniaturas, os atalhos valem para elas
            if let Some(a) = doc.filter(|a| a.pdf && a.fase == Fase::Pronta) {
                let escolheu = !a.escolhidas.is_empty();
                let f = match letra {
                    Some('c') if escolheu && a.selecao.is_none() => Some(Folha::Copiar),
                    Some('x') if escolheu => Some(Folha::Recortar),
                    Some('a') if escolheu => Some(Folha::Todas),
                    Some('d') => Some(Folha::Duplicar),
                    Some('v') if self.copiadas.is_some() => Some(Folha::Colar),
                    _ => None,
                };
                if let Some(f) = f {
                    return Some(Acao::Folha(f));
                }
            }
            return Some(match letra.or(numerico)? {
                'o' => Acao::Escolher,
                'w' => Acao::FecharAba(doc?.id),
                'c' => Acao::Copiar,
                'a' => Acao::Tudo,
                'f' => Acao::Buscar,
                'g' => Acao::IrPara,
                's' if shift => Acao::SalvarComo,
                's' => Acao::Salvar,
                'z' if shift => Acao::Refazer,
                'z' => Acao::Desfazer,
                'y' => Acao::Refazer,
                'p' => Acao::Imprimir,
                '=' | '+' => Acao::Zoom(1.25),
                '-' => Acao::Zoom(0.8),
                '0' => Acao::Zoom(0.0),
                _ => return None,
            });
        }
        let (v, duas) = (self.vista(), self.pref.duas);
        if let (Lugar::Bancada(_), Key::Delete) = (self.lugar, k) {
            return Some(Acao::Mudar(Mudar::ApagarPagina));
        }
        if matches!(self.lugar, Lugar::Recentes | Lugar::Configuracoes | Lugar::Ferramentas | Lugar::Bancada(_)) {
            let max = (self.altura - self.tamanho().1).max(0.0);
            let passo = match k {
                Key::Down => 60.0,
                Key::Up => -60.0,
                Key::PageDown => 400.0,
                Key::PageUp => -400.0,
                _ => 0.0,
            };
            if let Lugar::Bancada(_) = self.lugar {
                self.rolar_bancada(self.mouse.0, passo);
            } else {
                self.rolagem = (self.rolagem + passo).clamp(0.0, max);
            }
            return None;
        }
        let a = self.folhas()?;
        if a.medindo.pontos.is_some() {
            match k {
                Key::Enter | Key::KPEnter => return Some(Acao::Medir(Medir::Terminar)),
                Key::BackSpace => {
                    self.tirar_ponto();
                    return None;
                }
                _ => {}
            }
        }
        if k == Key::Delete && a.anotacao.is_some() {
            return Some(Acao::ApagarAnotacao);
        }
        if k == Key::Delete && a.pdf && !a.escolhidas.is_empty() {
            return Some(Acao::Folha(Folha::Excluir));
        }
        if k == Key::F3 {
            return Some(Acao::Proximo(if shift { -1 } else { 1 }));
        }
        let espaco = letra == Some(' ');
        let passo = match k {
            Key::PageDown => 0.9,
            Key::PageUp => -0.9,
            _ if espaco => if shift { -0.9 } else { 0.9 },
            Key::Down => 0.12,
            Key::Up => -0.12,
            Key::Home => f32::NEG_INFINITY,
            Key::End => f32::INFINITY,
            Key::Left => {
                a.rolagem.0 -= 60.0;
                0.0
            }
            Key::Right => {
                a.rolagem.0 += 60.0;
                0.0
            }
            _ => return None,
        };
        a.leu();
        a.rolagem.1 = (a.rolagem.1 + passo * v.h).clamp(-1e9, 1e9);
        a.limitar(&v, duas);
        None
    }

    // ---------- Ações ----------

    /// Fecha o que estiver por cima; sem nada por cima, larga a ferramenta ou a seleção.
    fn voltar(&mut self) {
        self.sujo = true;
        if self.dialogo.take().is_some() {
            if self.uso == Some(Uso::Real) {
                self.desistir_da_escala();
            }
            self.largar_campo(false);
            self.saindo = false;
            if let Some(a) = self.aba() {
                a.fechar_ao_salvar = false;
            }
            return;
        }
        if self.lista.take().is_some() || self.assina.take().is_some() || self.foco.take().is_some() {
            return;
        }
        if let Lugar::Bancada(q) = self.lugar {
            if self.bancada().is_none_or(|b| b.tocada.take().is_none()) && q != Qual::Converter {
                self.ir(Lugar::Ferramentas);
            }
            return;
        }
        let Some(a) = self.aba() else { return };
        if a.medindo.pontos.take().is_some() {
            return;
        }
        if a.anotacao.take().is_some() || a.selecao.take().is_some() || a.posta.take().is_some() {
            return;
        }
        if a.busca.aberta {
            return self.fechar_busca();
        }
        if !a.tarjas.is_empty() {
            a.tarjas.pop();
            return;
        }
        if a.corte.take().is_some() {
            return;
        }
        if a.ferramenta.is_none() {
            a.escolhidas.clear();
        }
        a.ferramenta = None;
        a.largar_medida();
        self.acertar_rolagem();
    }

    fn acertar_rolagem(&mut self) {
        let (v, duas) = (self.vista(), self.pref.duas);
        if let Some(a) = self.folhas() {
            a.limitar(&v, duas);
        }
        self.sujo = true;
    }

    fn por_assinatura(&mut self, png: Vec<u8>) {
        self.assina = None;
        let (v, duas) = (self.vista(), self.pref.duas);
        let Some(img) = imagem_solta(&png) else { return self.avisar("Não foi possível ler a assinatura.") };
        let forma = img.h() as f32 / img.w().max(1) as f32;
        let Some(a) = self.folhas() else { return };
        let i = a.atual(&v, duas);
        let (w, h) = a.tamanhos[i];
        let lw = (w * 0.3).min(h * 0.3 / forma);
        // Nasce no meio do que está na tela
        let q = a.visiveis(&v, duas).into_iter().find(|q| q.0 == i).map_or(v, |q| q.1);
        let (cx, cy) = a.no_papel(&q, v.cx(), v.cy());
        let area = r((cx - lw / 2.0).clamp(0.0, w - lw), (cy - lw * forma / 2.0).clamp(0.0, (h - lw * forma).max(0.0)), lw, lw * forma);
        a.posta = Some(Posta { pagina: i, png, imagem: img, area });
        a.ferramenta = None;
        self.acertar_rolagem();
    }

    fn mais(&mut self) {
        let Pref { painel, duas, noturno } = Pref { painel: self.pref.painel, duas: self.pref.duas, noturno: self.pref.noturno };
        let Some(a) = self.aba() else { return };
        let mut l: Vec<(String, bool, Acao)> = Vec::new();
        let mut por = |t: &str, m: bool, a: Acao| l.push((t.into(), m, a));
        if a.fase == Fase::Pronta {
            por("Ir para página…\tCtrl+G", false, Acao::IrPara);
            por("Ajustar à largura", false, Acao::Ajustar { inteira: false });
            por("Página inteira", false, Acao::Ajustar { inteira: true });
            por("", false, Acao::Nada);
            por("Miniaturas", painel == 'm', Acao::Painel('m'));
            if !a.sumario.is_empty() {
                por("Sumário", painel == 's', Acao::Painel('s'));
            }
            por("Duas páginas", duas, Acao::Duas);
            por("Modo noturno", noturno, Acao::Noturno);
            por("", false, Acao::Nada);
        }
        if a.pdf {
            por("Salvar como…\tCtrl+Shift+S", false, Acao::SalvarComo);
        }
        por("Imprimir…\tCtrl+P", false, Acao::Imprimir);
        por("Converter…", false, Acao::Levar(Qual::Converter, a.caminho.clone()));
        por("Abrir a pasta do arquivo", false, Acao::AbrirPasta);
        self.abrir_lista(&Acao::Mais, l);
    }

    /// As ações que não abrem um diálogo do Windows.
    fn agir(&mut self, acao: Acao) {
        self.sujo = true;
        let (v, duas) = (self.vista(), self.pref.duas);
        if self.lista.is_some() && acao != Acao::Mais {
            self.lista = None;
        }
        match acao {
            Acao::Ir(l) => self.ir(l),
            Acao::Abrir(p) => self.abrir(&p),
            Acao::FecharAba(id) => self.fechar_aba(id),
            Acao::Descartar(id) => {
                self.dialogo = None;
                if let Some(a) = self.abas.iter_mut().find(|a| a.id == id) {
                    a.situacao.alterado = false;
                }
                self.tirar_aba(id);
            }
            Acao::Filtro(f) => (self.filtro, self.rolagem) = (f, 0.0),
            Acao::TirarRecente(p) => {
                self.dialogo = None;
                self.recentes.retain(|r| r.caminho != p);
                self.guardar_recentes();
            }
            Acao::LimparRecentes => {
                self.recentes.clear();
                self.filtro = None;
                self.guardar_recentes();
            }
            Acao::Digitar(u) => {
                let valor = match &u {
                    Uso::Recentes => self.procurado.clone(),
                    Uso::Busca => self.aba().map(|a| a.busca.texto.clone()).unwrap_or_default(),
                    Uso::Ficha(f) => {
                        if self.ocupada() {
                            return;
                        }
                        let Some(b) = self.bancada() else { return };
                        b.tocou_no_campo(*f);
                        b.valor(*f).to_string()
                    }
                    _ => String::new(),
                };
                self.digitar(u, &valor);
            }
            Acao::Grupo(g) => {
                self.grupo = (self.grupo != Some(g)).then_some(g);
                let fica = self.grupo;
                if let Some(a) = self.folhas() {
                    a.ferramenta = a.ferramenta.filter(|f| fica == Some(Grupo::da(*f)));
                    a.posta = a.posta.take().filter(|_| fica == Some(Grupo::Assinar));
                    a.corte = None;
                    a.rolagem_lateral = 0.0;
                    a.largar_medida();
                }
                self.acertar_rolagem();
            }
            Acao::Folha(f) => self.agir_nas_folhas(f),
            Acao::Medir(m) => self.agir_no_medir(m),
            Acao::Comentar(c) => self.agir_no_comentar(c),
            Acao::Comparar(c) => self.agir_na_comparacao(c),
            Acao::Usar(f) => {
                self.grupo = Some(Grupo::da(f));
                if self.aba().is_some_and(|a| a.busca.aberta) {
                    self.fechar_busca();
                }
                if let Some(a) = self.folhas() {
                    a.ferramenta = (a.ferramenta != Some(f)).then_some(f);
                    (a.selecao, a.anotacao, a.posta, a.corte) = (None, None, None, None);
                    a.largar_medida();
                }
                self.acertar_rolagem();
                // Medir na escala errada engana: na primeira vez, a pergunta vem antes
                if matches!(f, Ferramenta::Medir(_)) && self.aba().is_some_and(|a| a.escala.is_none() && a.ferramenta.is_some()) {
                    self.agir_no_medir(Medir::EscolherEscala);
                }
            }
            Acao::PorCor(c) => {
                let k = App::cor_da(self.aba().and_then(|a| a.ferramenta));
                self.cores[k] = c;
                if k == 2 && self.uso.is_some() {
                    self.campo.set_text_color(cor(CORES[c].1));
                }
            }
            Acao::Espessura(d) => self.espessura = (self.espessura + d).clamp(0.5, 12.0),
            Acao::Letra(d) => self.letra = (self.letra + d).clamp(6.0, 72.0),
            Acao::Desfazer | Acao::Refazer => {
                self.largar_campo(true);
                if let Some(a) = self.aba() {
                    if acao == Acao::Desfazer && a.situacao.pode_desfazer {
                        a.pedir(Pedido::Desfazer);
                    } else if acao == Acao::Refazer && a.situacao.pode_refazer {
                        a.pedir(Pedido::Refazer);
                    }
                }
            }
            Acao::Zoom(k) => {
                if let Some(a) = self.folhas() {
                    a.mudar_zoom(if k == 0.0 { 1.0 } else { a.zoom * k }, &v, duas, v.cx(), v.y + v.h * 0.35);
                } else if self.aba().is_some_and(|a| a.fase == Fase::Texto) {
                    let t = if k == 0.0 { self.tela.p(14.0) } else { (self.leitor.text_size() as f32 * k.clamp(0.87, 1.15)).round() as i32 };
                    self.leitor.set_text_size(t.clamp(6, 120));
                }
            }
            Acao::Ajustar { inteira } => {
                if let Some(a) = self.folhas() {
                    let (z, i) = (a.ajuste(&v, duas, inteira), a.atual(&v, duas));
                    a.zoom = z;
                    a.ir_para(i, &v, duas);
                }
            }
            Acao::Buscar => {
                let Some(a) = self.aba().filter(|a| matches!(a.fase, Fase::Pronta | Fase::Texto)) else { return };
                let t = a.texto_selecionado().filter(|t| t.len() < 60 && !t.contains('\n')).unwrap_or(a.busca.texto.clone());
                a.busca.aberta = true;
                let novo = t != a.busca.texto;
                self.acertar_rolagem();
                self.digitar(Uso::Busca, &t);
                if novo {
                    self.buscar(t);
                }
            }
            Acao::Proximo(p) => self.proximo_achado(p),
            Acao::FecharBusca => self.fechar_busca(),
            Acao::IrPara => {
                let Some(n) = self.folhas().map(|a| a.tamanhos.len()) else { return };
                self.dialogo = Some(Dialogo {
                    titulo: "Ir para página".into(),
                    texto: format!("De 1 a {n}"),
                    botoes: vec![("Cancelar".into(), Acao::Voltar), ("Ir".into(), Acao::Confirmar)],
                    campo: Some(Uso::IrPara),
                });
                self.digitar(Uso::IrPara, "");
            }
            Acao::Pagina(p) => self.ir_para(p),
            Acao::Mais => {
                if self.lista.take().is_none() {
                    self.mais();
                }
            }
            Acao::Painel(p) => {
                let i = self.folhas().map(|a| a.atual(&v, duas));
                self.pref.painel = if self.pref.painel == p { 'n' } else { p };
                if let Some(i) = i {
                    self.ir_para(i);
                }
                if let Some(a) = self.aba() {
                    a.rolagem_painel = 0.0;
                }
            }
            Acao::Duas => {
                let i = self.folhas().map(|a| a.atual(&v, duas));
                self.pref.duas = !duas;
                if let Some(i) = i {
                    let novas = self.pref.duas;
                    if let Some(a) = self.folhas() {
                        a.zoom = a.ajuste(&v, novas, false).min(a.zoom.max(1.0));
                    }
                    self.ir_para(i);
                }
            }
            Acao::Noturno => {
                self.pref.noturno = !self.pref.noturno;
                for a in &mut self.abas {
                    a.esquecer_desenhos();
                }
            }
            Acao::Copiar => {
                let t = self.aba().and_then(|a| match &a.texto {
                    Some(b) => Some(b.selection_text()).filter(|t| !t.is_empty()),
                    None => a.texto_selecionado(),
                });
                if let Some(t) = t {
                    app::copy(&t);
                    self.avisar("Texto copiado");
                }
            }
            Acao::Tudo => {
                if let Some(a) = self.aba() {
                    if let Some(b) = &mut a.texto {
                        b.select(0, b.length());
                    } else if a.fase == Fase::Pronta {
                        let i = a.atual(&v, duas);
                        a.selecao = a.conteudos.get(&i).map(|c| (i, 0..c.texto.letras.len())).filter(|s| !s.1.is_empty());
                    }
                }
            }
            Acao::Salvar | Acao::SalvarPorCima => {
                self.dialogo = None;
                self.largar_campo(true);
                let Some(a) = self.aba() else { return };
                if a.pdf {
                    a.pedir(Pedido::Salvar { por_cima: acao == Acao::SalvarPorCima });
                }
            }
            Acao::Confirmar => {
                if self.dialogo.as_ref().is_some_and(|d| d.campo.is_some()) || matches!(self.uso, Some(Uso::Senha(_))) {
                    return self.terminou(true);
                }
                // É a pergunta de fechar com mudanças
                self.dialogo = None;
                if let Some(a) = self.aba() {
                    a.fechar_ao_salvar = true;
                    a.pedir(Pedido::Salvar { por_cima: false });
                }
            }
            Acao::Tarjar => {
                if let Some(a) = self.aba() {
                    let destino = livre(&ao_lado(&a.caminho, " - tarjado"));
                    a.pedir(Pedido::Tarjar { areas: a.areas_tarjadas(), destino });
                }
            }
            Acao::Assinar => {
                self.largar_campo(true);
                if self.folhas().is_none() {
                    return;
                }
                self.grupo = Some(Grupo::Assinar);
                let guardada = guardado::ler_assinatura(&self.pastas).and_then(|b| imagem_solta(&b));
                self.assina = Some(Assina { tracos: Vec::new(), guardada });
            }
            Acao::AssinaturaLimpar => {
                if let Some(a) = &mut self.assina {
                    a.tracos.clear();
                }
            }
            Acao::AssinaturaEsquecer => {
                guardado::esquecer_assinatura(&self.pastas);
                if let Some(a) = &mut self.assina {
                    a.guardada = None;
                }
            }
            Acao::AssinaturaGuardada => {
                if let Some(b) = guardado::ler_assinatura(&self.pastas) {
                    self.por_assinatura(b);
                }
            }
            Acao::AssinaturaDesenhada => {
                let Some(t) = self.assina.as_ref().map(|a| &a.tracos).filter(|t| !t.is_empty()) else { return };
                // Três vezes maior que na tela, para não serrilhar no papel
                let t: Vec<Vec<_>> = t.iter().map(|l| l.iter().map(|p| (p.0 * 3.0, p.1 * 3.0)).collect()).collect();
                let i = de_tracos(&t, (PAPEL.0 * 3.0) as u32, (PAPEL.1 * 3.0) as u32, 8.0, [0x1B, 0x1D, 0x22]);
                self.guardar_e_por(i, false);
            }
            Acao::FixarAssinatura => {
                if let Some(a) = self.folhas()
                    && let Some(p) = a.posta.take()
                {
                    let r = p.area;
                    a.pedir(Pedido::Imagem { pagina: p.pagina, png: p.png, area: [r.x, r.y, r.dir(), r.pe()] });
                }
            }
            Acao::ApagarAnotacao => {
                if let Some(a) = self.folhas()
                    && let Some((pagina, indice, _)) = a.anotacao.take()
                {
                    a.pedir(Pedido::Apagar { pagina, indice });
                }
            }
            Acao::Opcao { pagina, x, y, valor } => {
                if let Some(a) = self.aba() {
                    a.pedir(Pedido::Preencher { pagina, x, y, valor });
                }
            }
            Acao::Voltar => self.voltar(),
            Acao::AbrirFora | Acao::AbrirPasta => {
                let Some(p) = self.aba().map(|a| a.caminho.clone()) else { return };
                let alvo = if acao == Acao::AbrirPasta { p.parent().unwrap_or(&p) } else { &p };
                if !win::abrir_fora(alvo.as_os_str()) {
                    self.avisar("O Windows não tem um programa para este arquivo.");
                }
            }
            Acao::PastaDe(p) => {
                win::abrir_fora(p.parent().unwrap_or(&p).as_os_str());
            }
            Acao::Site(u) => {
                win::abrir_fora(u.as_ref());
            }
            Acao::Sair => self.sair(),
            Acao::Ferramenta(q) => self.ir(Lugar::Bancada(q)),
            Acao::Levar(q, p) => self.levar(q, vec![p]),
            Acao::Mudar(m) => {
                if self.ocupada() {
                    return self.avisar("Espere terminar ou cancele antes.");
                }
                let dado = matches!(m, Mudar::Dado(_));
                let Some(b) = self.bancada() else { return };
                b.mudar(m);
                let (f, v) = (b.ultima(), b.valor(b.ultima()).to_string());
                if dado {
                    self.digitar(Uso::Ficha(f), &v);
                }
            }
            Acao::TrocarDestino => {
                let Some(b) = self.bancada() else { return };
                let outra = b.destino.is_some();
                let itens = vec![
                    ("Mesma pasta de cada original".to_string(), !outra, Acao::Destino(false)),
                    ("Escolher outra pasta…".into(), outra, Acao::Destino(true)),
                ];
                self.abrir_lista(&Acao::TrocarDestino, itens);
            }
            Acao::Destino(false) => {
                if let Some(b) = self.bancada() {
                    b.destino = None;
                }
            }
            Acao::Comecar => self.comecar(),
            Acao::Parar => {
                if let Some(t) = &mut self.tarefa {
                    t.parar.store(true, Ordering::Relaxed);
                    t.texto = "Cancelando".into();
                }
            }
            Acao::PararESair => {
                self.dialogo = None;
                match &self.tarefa {
                    Some(t) => {
                        t.parar.store(true, Ordering::Relaxed);
                        self.sair_ao_parar = true;
                    }
                    None => self.sair(),
                }
            }
            Acao::DesfazerNomes => {
                if let Some(b) = self.bancada() {
                    let agora = b.caminhos();
                    let m = b.desfazer_nomes();
                    let antes = b.caminhos();
                    self.recentes_mudaram(&agora, &antes);
                    self.avisar(m);
                }
            }
            Acao::AbrirGerado(p) => {
                // Uma pasta, um Word ou um Excel abrem no programa deles
                if p.is_file() && matches!(tipo(&nome(&p), b""), Tipo::Paginas | Tipo::Texto) {
                    self.abrir(&p);
                } else if !win::abrir_fora(p.as_os_str()) {
                    self.avisar("O Windows não tem um programa para este arquivo.");
                }
            }
            Acao::AbrirCom(true) => match win::entrar_no_abrir_com(&TIPOS) {
                Ok(()) => self.avisar("O Documentos entrou no \"Abrir com\" do Windows"),
                Err(e) => self.avisar(format!("O Windows não deixou mudar o \"Abrir com\": {e}")),
            },
            Acao::AbrirCom(false) => {
                win::sair_do_abrir_com(&TIPOS);
                self.avisar("O Documentos saiu do \"Abrir com\" do Windows");
            }
            Acao::Licencas => {
                if let Some(p) = licencas() {
                    self.abrir(&p);
                }
            }
            Acao::Janela(b) => win::botao(self.janela.raw_handle() as _, b),
            Acao::EscolherTema => {
                let l = [Escolha::Claro, Escolha::Escuro, Escolha::Windows];
                let itens = l.into_iter().map(|e| (crate::pintura::nome_do_tema(e).to_string(), e == self.pref.tema, Acao::Tema(e))).collect();
                self.abrir_lista(&Acao::EscolherTema, itens);
            }
            Acao::Tema(e) => {
                self.pref.tema = e;
                self.guardar_preferencias();
            }
            Acao::Mica => {
                self.pref.mica = Some(!self.quer_mica());
                self.guardar_preferencias();
                self.vestir_moldura();
            }
            Acao::Destaque => {
                self.pref.destaque = !self.pref.destaque;
                self.guardar_preferencias();
            }
            Acao::Acrescentar | Acao::PastaInteira | Acao::Destino(true) | Acao::CriarDoCopiado | Acao::ImagemDaMarca => {}
            Acao::Nada | Acao::Escolher | Acao::SalvarComo | Acao::TarjarEm | Acao::Imprimir | Acao::AssinaturaImagem => {}
        }
    }

    fn guardar_e_por(&mut self, i: image::RgbaImage, tirar_fundo: bool) {
        let Some(i) = preparar(&i, tirar_fundo) else { return self.avisar("Não sobrou nenhum traço na imagem.") };
        match imagem::codificar(&i.into(), "png", 100) {
            Ok(b) => {
                if let Err(e) = guardado::gravar_assinatura(&self.pastas, &b) {
                    eprintln!("assinatura: {e}");
                }
                self.por_assinatura(b);
            }
            Err(e) => self.avisar(e.to_string()),
        }
    }

    /// Prepara o próximo desenho: pede as páginas que faltam e põe os campos no lugar.
    fn arrumar(&mut self) {
        self.arrumar_bancada();
        let (v, duas, esc) = (self.vista(), self.pref.duas, self.tela.esc);
        let (mesa, painel) = (self.mesa(), self.pref.painel);
        if let Some(a) = self.folhas() {
            a.acompanhar(mesa.y);
            if a.zoom == 0.0 {
                a.zoom = 1.0;
                a.zoom = a.ajuste(&v, duas, false).min(1.0);
                let p = a.voltar_a.min(a.tamanhos.len() - 1);
                a.ir_para(p, &v, duas);
            }
            a.limitar(&v, duas);
            let minis = if painel == 'm' { a.minis_visiveis(&mesa) } else { Vec::new() };
            a.pedir_desenhos(&v, duas, esc, &minis);
            a.pedir_linhas(&v, duas);
        }
    }

    /// Mostra o campo de digitar e o leitor de texto onde o desenho deixou lugar para eles.
    fn por_campos(&mut self) {
        let tela = |s: &Tela, a: R| s.px(a);
        if let (Some(_), Some((a, letra))) = (&self.uso, self.campo_em) {
            let (x, y, w, h) = tela(&self.tela, a);
            let c = &mut self.campo;
            if (c.x(), c.y(), c.w(), c.h()) != (x, y, w, h) || !c.visible() {
                c.set_text_size(self.tela.p(letra));
                c.resize(x, y, w, h);
                c.show();
                let _ = c.take_focus();
                self.sujo = true;
            }
        }
        match self.texto_em {
            Some(a) => {
                let (x, y, w, h) = tela(&self.tela, a);
                let l = &mut self.leitor;
                if (l.x(), l.y(), l.w(), l.h()) != (x, y, w, h) || !l.visible() {
                    l.resize(x, y, w, h);
                    l.show();
                    self.sujo = true;
                }
            }
            None if self.leitor.visible() => {
                self.leitor.hide();
                self.sujo = true;
            }
            None => {}
        }
    }
}

struct Pref {
    painel: char,
    duas: bool,
    noturno: bool,
}

impl Aba {
    fn mostrar_achado(&mut self, v: &R, duas: bool) {
        if let Some((p, f)) = self.busca.acertos.get(self.busca.atual).and_then(|x| Some((x.pagina, *x.faixas.first()?))) {
            self.mostrar(p, f[0], f[1], v, duas);
        }
    }

    fn areas_tarjadas(&self) -> Vec<(usize, [f32; 4])> {
        self.tarjas.iter().map(|(p, r)| (*p, [r.x, r.y, r.dir(), r.pe()])).collect()
    }

    /// Alto e altura da miniatura [i] no rolo do painel.
    pub fn mini(&self, i: usize) -> (f32, f32) {
        let h = |t: &(f32, f32)| (crate::aba::LARGURA_MINI * t.1 / t.0).min(240.0);
        (20.0 + self.tamanhos[..i].iter().map(|t| h(t) + 36.0).sum::<f32>(), h(&self.tamanhos[i]))
    }

    pub fn altura_painel(&self, painel: char) -> f32 {
        match painel {
            'm' => self.mini(self.tamanhos.len() - 1).0 + 280.0,
            _ => self.sumario.len() as f32 * 32.0 + 32.0,
        }
    }

    pub fn minis_visiveis(&self, mesa: &R) -> Vec<usize> {
        let mut y = 20.0 - self.rolagem_painel;
        let mut l = Vec::new();
        for (i, t) in self.tamanhos.iter().enumerate() {
            let h = (crate::aba::LARGURA_MINI * t.1 / t.0).min(240.0);
            if y + h > 0.0 && y < mesa.h {
                l.push(i);
            }
            y += h + 36.0;
        }
        l
    }
}

fn fracoes(c: u32) -> [f32; 3] {
    [16, 8, 0].map(|k| ((c >> k) & 255) as f32 / 255.0)
}

fn imagem_solta(png: &[u8]) -> Option<RgbImage> {
    let i = imagem::ler(png).ok()?.to_rgba8();
    RgbImage::new(&i, i.width() as i32, i.height() as i32, fltk::enums::ColorDepth::Rgba8).ok()
}

fn ler_texto(p: &Path) -> Result<TextBuffer, Erro> {
    if std::fs::metadata(p)?.len() > MAIOR_TEXTO {
        return Err(Erro::Aviso("Este texto passa de 30 MB. Abra num editor de texto.".into()));
    }
    let mut b = TextBuffer::default();
    // O leitor para no primeiro caractere nulo
    b.set_text(&decodificar(&std::fs::read(p)?).replace('\0', "\u{FFFD}"));
    Ok(b)
}

// ---------- Fora do estado: diálogos do Windows param o programa até a pessoa responder ----------

type Eu = Rc<RefCell<App>>;

fn escolher_arquivos(titulo: &str, varios: bool, filtro: &str) -> Vec<PathBuf> {
    let mut d = dialog::NativeFileChooser::new(if varios { dialog::FileDialogType::BrowseMultiFile } else { dialog::FileDialogType::BrowseFile });
    d.set_title(titulo);
    if !filtro.is_empty() {
        d.set_filter(filtro);
    }
    match d.try_show() {
        Ok(dialog::FileDialogAction::Success) => d.filenames().into_iter().filter(|p| !p.as_os_str().is_empty()).collect(),
        _ => Vec::new(),
    }
}

fn escolher_pasta(titulo: &str) -> Option<PathBuf> {
    let mut d = dialog::NativeFileChooser::new(dialog::FileDialogType::BrowseDir);
    d.set_title(titulo);
    matches!(d.try_show(), Ok(dialog::FileDialogAction::Success)).then(|| d.filename()).filter(|p| p.is_dir())
}

thread_local! {
    /// O autoteste não tem quem responda ao diálogo do Windows: ele diz aqui onde salvar.
    pub static DESTINO: RefCell<Option<PathBuf>> = const { RefCell::new(None) };
}

/// Pergunta onde salvar. O Windows já pergunta antes de trocar um arquivo que existe.
fn escolher_destino(sugestao: &Path) -> Option<PathBuf> {
    if let Some(p) = DESTINO.take() {
        return Some(p);
    }
    let mut d = dialog::NativeFileChooser::new(dialog::FileDialogType::BrowseSaveFile);
    d.set_title("Salvar como");
    let tipo = sugestao.extension().map_or("pdf".to_string(), |e| e.to_string_lossy().to_lowercase());
    d.set_filter(&if tipo == "pdf" { "PDF\t*.pdf".to_string() } else { format!("Tabela\t*.{tipo}") });
    d.set_option(dialog::FileDialogOptions::SaveAsConfirm);
    if let Some(p) = sugestao.parent().filter(|p| !p.as_os_str().is_empty()) {
        let _ = d.set_directory(&p);
    }
    d.set_preset_file(&nome(sugestao));
    if !matches!(d.try_show(), Ok(dialog::FileDialogAction::Success)) {
        return None;
    }
    let p = d.filename();
    if p.as_os_str().is_empty() {
        return None;
    }
    if p.extension().is_some_and(|e| e.eq_ignore_ascii_case(&tipo)) {
        return Some(p);
    }
    // Com a extensão acrescentada o nome é outro, e o Windows não perguntou por ele
    let mut n = p.into_os_string();
    n.push(format!(".{tipo}"));
    Some(livre(Path::new(&n)))
}

/// A imagem ou o texto que o sistema entregou.
fn colado() -> Option<Copiado> {
    if let Some(app::ClipboardEvent::Image(Some(i))) = app::event_clipboard() {
        let (w, h) = (i.data_w() as u32, i.data_h() as u32);
        let i = i.convert(fltk::enums::ColorDepth::Rgb8).ok()?;
        return imagem::de_rgb(Imagem { w: w as usize, h: h as usize, rgb: i.to_rgb_data() }).ok().map(Copiado::Imagem);
    }
    Some(app::event_text()).filter(|t| !t.trim().is_empty()).map(Copiado::Texto)
}

pub fn executar(eu: &Eu, acao: Acao) {
    match acao {
        Acao::Escolher => {
            eu.borrow_mut().largar_campo(true);
            for p in escolher_arquivos("Abrir arquivo", true, "") {
                eu.borrow_mut().abrir(&p);
            }
        }
        Acao::SalvarComo => {
            let atual = {
                let mut a = eu.borrow_mut();
                a.dialogo = None;
                a.lista = None;
                a.largar_campo(true);
                a.aba().filter(|a| a.pdf).map(|a| a.caminho.clone())
            };
            let destino = atual.and_then(|p| escolher_destino(&p));
            let mut a = eu.borrow_mut();
            match destino {
                Some(d) => {
                    if let Some(a) = a.aba() {
                        a.pedir(Pedido::SalvarComo(d));
                    }
                }
                // Desistiu: a aba não fecha sozinha na próxima vez que salvar
                None => {
                    a.saindo = false;
                    if let Some(a) = a.aba() {
                        a.fechar_ao_salvar = false;
                    }
                }
            }
        }
        Acao::TarjarEm => {
            let atual = {
                let mut a = eu.borrow_mut();
                a.dialogo = None;
                a.aba().map(|a| ao_lado(&a.caminho, " - tarjado"))
            };
            if let Some(d) = atual.and_then(|p| escolher_destino(&p))
                && let Some(a) = eu.borrow_mut().aba()
            {
                a.pedir(Pedido::Tarjar { areas: a.areas_tarjadas(), destino: livre(&d) });
            }
        }
        Acao::ImagemDaMarca => {
            if let Some(p) = escolher_arquivos("Imagem da marca-d'água", false, IMAGENS).first() {
                let mut a = eu.borrow_mut();
                match imagem::abrir(p).and_then(|i| imagem::codificar(&imagem::caber(i, 1600), "png", 100)) {
                    Ok(b) => {
                        if let Some(x) = a.bancada() {
                            x.por_logo(nome(p), b);
                        }
                    }
                    Err(e) => a.avisar(e.to_string()),
                }
            }
        }
        Acao::AssinaturaImagem => {
            let filtro = IMAGENS;
            if let Some(p) = escolher_arquivos("Imagem da assinatura", false, filtro).first() {
                let mut a = eu.borrow_mut();
                match imagem::abrir(p) {
                    Ok(i) => {
                        let i = imagem::caber(i, 1600).to_rgba8();
                        let papel = !transparente(&i);
                        a.guardar_e_por(i, papel);
                    }
                    Err(e) => a.avisar(e.to_string()),
                }
            }
        }
        Acao::Imprimir => {
            {
                let mut a = eu.borrow_mut();
                a.lista = None;
                a.largar_campo(true);
            }
            if let Err(e) = imprimir(eu) {
                eu.borrow_mut().avisar(e.to_string());
            }
        }
        Acao::Ferramenta(Qual::Copiado) => {
            let quadro = {
                let mut a = eu.borrow_mut();
                a.largar_campo(true);
                a.colando = true;
                a.quadro.clone()
            };
            let imagem = app::clipboard_contains(app::ClipboardContent::Image);
            // Fora do Windows, a resposta é não quando quem copiou foi este programa: pede assim mesmo
            let texto = !cfg!(windows) || app::clipboard_contains(app::ClipboardContent::Text);
            match quadro {
                Some(q) if imagem => app::paste_image(&q),
                Some(q) if texto => app::paste_text(&q),
                _ => {
                    let mut a = eu.borrow_mut();
                    a.colando = false;
                    a.avisar(NADA_COPIADO);
                }
            }
        }
        Acao::CriarDoCopiado => {
            let Some(c) = eu.borrow_mut().copiado.take() else { return };
            let sugestao = if matches!(c, Copiado::Imagem(_)) { "Imagem copiada.pdf" } else { "Texto copiado.pdf" };
            if let Some(d) = escolher_destino(Path::new(sugestao)) {
                let r = bancada::pdf_do_copiado(&c, &livre(&d));
                eu.borrow_mut().criou(r);
            }
        }
        Acao::Comecar if eu.borrow().lugar == Lugar::Bancada(Qual::EmBranco) => {
            eu.borrow_mut().largar_campo(true);
            if eu.borrow_mut().bancada().is_none_or(|b| !b.pronta()) {
                return;
            }
            if let Some(d) = escolher_destino(Path::new("Sem título.pdf")) {
                let mut a = eu.borrow_mut();
                let r = a.bancada().map(|b| b.criar_em_branco(&livre(&d)));
                if let Some(r) = r {
                    a.criou(r);
                }
            }
        }
        Acao::Ferramenta(q) if q.no_editor() => {
            eu.borrow_mut().largar_campo(true);
            if let Some(p) = escolher_arquivos(q.titulo(), false, q.filtro()).first() {
                eu.borrow_mut().levar(q, vec![p.clone()]);
            }
        }
        Acao::Acrescentar => {
            let Lugar::Bancada(q) = eu.borrow().lugar else { return };
            if !eu.borrow_mut().ocupada() {
                let l = escolher_arquivos(q.titulo(), !q.paginas(), q.filtro());
                if !l.is_empty() {
                    eu.borrow_mut().levar(q, l);
                }
            }
        }
        Acao::PastaInteira => {
            let Lugar::Bancada(q) = eu.borrow().lugar else { return };
            if let Some(p) = escolher_pasta("Pasta dos arquivos").filter(|_| !eu.borrow_mut().ocupada()) {
                eu.borrow_mut().levar(q, vec![p]);
            }
        }
        Acao::Destino(true) => {
            eu.borrow_mut().lista = None;
            if let Some(p) = escolher_pasta("Onde salvar")
                && let Some(b) = eu.borrow_mut().bancada()
            {
                b.destino = Some(p);
            }
        }
        Acao::Folha(f @ (Folha::Inserir | Folha::Substituir)) => {
            {
                let mut a = eu.borrow_mut();
                a.lista = None;
                a.largar_campo(true);
            }
            let titulo = if f == Folha::Inserir { "Inserir as páginas de" } else { "Substituir pelas páginas de" };
            if let Some(p) = escolher_arquivos(titulo, false, Qual::Juntar.filtro()).into_iter().next() {
                let mut a = eu.borrow_mut();
                if f == Folha::Inserir { a.inserir_arquivo(p) } else { a.substituir_por(p) }
            }
        }
        Acao::Folha(Folha::Extrair) => {
            let sugestao = {
                let mut a = eu.borrow_mut();
                a.lista = None;
                a.largar_campo(true);
                a.nome_do_extraido()
            };
            if let Some(d) = sugestao.and_then(|p| escolher_destino(&p)) {
                eu.borrow_mut().extrair_para(&d);
            }
        }
        Acao::Medir(Medir::Exportar) => {
            let sugestao = eu.borrow_mut().nome_da_tabela();
            if let Some(d) = sugestao.and_then(|p| escolher_destino(&p)) {
                eu.borrow_mut().exportar_para(&d);
            }
        }
        a => eu.borrow_mut().agir(a),
    }
    eu.borrow_mut().sujo = true;
}

/// Manda o documento da frente, como está na tela, para o diálogo de impressão do Windows.
fn imprimir(eu: &Eu) -> Result<(), Erro> {
    let falha = |e: fltk::prelude::FltkError| Erro::Falhou(format!("impressão: {e}"));
    let (motor, total) = {
        let mut a = eu.borrow_mut();
        let Some(a) = a.aba() else { return Ok(()) };
        match a.fase {
            Fase::Pronta => (None, a.tamanhos.len()),
            Fase::Texto => {
                // O texto corrido é diagramado em folhas só para imprimir
                let (s, r) = channel();
                let m = Motor::abrir(a.caminho.clone(), String::new(), true, move |x| {
                    let _ = s.send(x);
                });
                match r.recv() {
                    Ok(Resposta::Abriu { tamanhos, .. }) => (Some(m), tamanhos.len()),
                    Ok(Resposta::NaoAbriu(e)) => return Err(e),
                    _ => return Err(Erro::Falhou("o texto não pôde ser preparado".into())),
                }
            }
            _ => return Ok(()),
        }
    };
    let mut p = printer::Printer::default();
    // Fechar o diálogo sem imprimir também chega aqui como erro
    let Ok((de, ate)) = p.begin_job(total as i32) else { return Ok(()) };
    let (de, ate) = (de.unwrap_or(1).max(1) as usize, ate.map_or(total, |x| x as usize).min(total));
    let mut r = Ok(());
    for i in de..=ate {
        let (volta, chega) = channel();
        // 300 pontos por polegada numa A4
        let pedido = Pedido::Imprimir { pagina: i - 1, lado: 3508.0, volta };
        match &motor {
            Some(m) => m.pedir(pedido),
            None => {
                if let Some(a) = eu.borrow_mut().aba() {
                    a.pedir(pedido);
                }
            }
        }
        r = chega.recv().map_err(|_| Erro::Falhou("o documento foi fechado".into())).and_then(|x| x).and_then(|img| {
            p.begin_page().map_err(falha)?;
            folha_impressa(&p, img)?;
            p.end_page().map_err(falha)
        });
        if r.is_err() {
            break;
        }
    }
    p.end_job();
    r
}

/// A página centrada na folha, deitada se couber melhor assim.
fn folha_impressa(p: &printer::Printer, img: Imagem) -> Result<(), Erro> {
    let (w, h) = p.printable_rect();
    let img = if (img.w > img.h) != (w > h) { img.girada(1) } else { img };
    let k = (w as f32 / img.w as f32).min(h as f32 / img.h as f32);
    let (iw, ih) = ((img.w as f32 * k) as i32, (img.h as f32 * k) as i32);
    let mut i = para_tela(&img).ok_or(Erro::Falhou("a página não pôde ser impressa".into()))?;
    i.scale(iw, ih, false, true);
    i.draw((w - iw) / 2, (h - ih) / 2, iw, ih);
    Ok(())
}

/// Caminhos de arquivos soltos na janela: um por linha, às vezes como endereço.
fn soltos(t: &str) -> Vec<PathBuf> {
    t.lines().map(str::trim).filter(|l| !l.is_empty()).map(|l| PathBuf::from(l.strip_prefix("file://").unwrap_or(l))).collect()
}

fn evento(eu: &Eu, e: Evento) {
    let acao = {
        let mut a = eu.borrow_mut();
        match e {
            Evento::Apertou { x, y, botao, cliques } => a.apertou(x, y, botao, cliques),
            Evento::Moveu { x, y } => {
                a.moveu(x, y);
                None
            }
            Evento::Soltou { x, y } => {
                let acao = a.botao_solto(x, y);
                a.soltou(x, y);
                acao
            }
            Evento::Saiu => {
                (a.mouse, a.sujo) = ((-1.0, -1.0), true);
                None
            }
            Evento::Roda { x, y, dx, dy } => {
                a.roda(x, y, dx, dy);
                None
            }
            Evento::Tecla { tecla, ctrl, shift } => a.tecla(tecla, ctrl, shift),
            Evento::Largaram(t) => {
                a.largaram(soltos(&t));
                None
            }
            Evento::Colou(c) => {
                a.colando = false;
                match c {
                    None => {
                        a.avisar(NADA_COPIADO);
                        None
                    }
                    c => {
                        a.copiado = c;
                        Some(Acao::CriarDoCopiado)
                    }
                }
            }
            Evento::Digitou => {
                a.digitou();
                None
            }
            Evento::Terminou(certo) => {
                a.terminou(certo);
                None
            }
            Evento::Seguinte(volta) => {
                a.campo_seguinte(volta);
                None
            }
            Evento::Fechar => Some(Acao::Sair),
        }
    };
    if let Some(acao) = acao {
        executar(eu, acao);
    }
}

/// Uma volta do programa: espera, trata o que chegou e desenha se algo mudou.
pub fn volta(eu: &Eu, espera: f64) {
    let _ = app::wait_for(espera);
    eu.borrow_mut().receber();
    loop {
        let e = eu.borrow().fila.borrow_mut().pop_front();
        match e {
            Some(e) => evento(eu, e),
            None => break,
        }
    }
    let mut a = eu.borrow_mut();
    a.conferir_monitor();
    if a.aviso.as_ref().is_some_and(|x| x.1.elapsed() > Duration::from_secs(5)) {
        a.aviso = None;
        a.sujo = true;
    }
    if a.dica().is_some() {
        a.sujo = true;
    }
    a.arrumar();
    a.por_campos();
    if std::mem::take(&mut a.sujo) {
        a.janela.redraw();
    }
}
