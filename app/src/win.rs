// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Yago Roberto Reis Costa
//! O que só o Windows sabe: o tema, a cor de destaque, a moldura da janela e o Mica, abrir um arquivo no programa dele e a
//! lista do "Abrir com".

/// Os botões da ponta da barra de título.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Botao {
    Minimizar,
    /// Maximiza ou volta ao tamanho de antes.
    Maximizar,
    Fechar,
}

#[cfg(windows)]
mod sistema {
    use std::ffi::{OsStr, c_void};
    use std::os::windows::ffi::OsStrExt;
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};

    use super::Botao;

    #[link(name = "advapi32")]
    unsafe extern "system" {
        fn RegGetValueW(chave: isize, sub: *const u16, valor: *const u16, tipos: u32, tipo: *mut u32, dados: *mut c_void, tam: *mut u32) -> i32;
        fn RegSetKeyValueW(chave: isize, sub: *const u16, valor: *const u16, tipo: u32, dados: *const c_void, tam: u32) -> i32;
        fn RegDeleteKeyValueW(chave: isize, sub: *const u16, valor: *const u16) -> i32;
        fn RegDeleteTreeW(chave: isize, sub: *const u16) -> i32;
    }
    #[link(name = "dwmapi")]
    unsafe extern "system" {
        fn DwmSetWindowAttribute(janela: *mut c_void, qual: u32, valor: *const c_void, tam: u32) -> i32;
        fn DwmExtendFrameIntoClientArea(janela: *mut c_void, margens: *const [i32; 4]) -> i32;
    }
    #[link(name = "gdi32")]
    unsafe extern "system" {
        fn CreateCompatibleDC(dc: *mut c_void) -> *mut c_void;
        fn CreateDIBSection(dc: *mut c_void, b: *const Cabecalho, uso: u32, pontos: *mut *mut c_void, secao: *mut c_void, desvio: u32) -> *mut c_void;
        fn SelectObject(dc: *mut c_void, o: *mut c_void) -> *mut c_void;
        fn BitBlt(d: *mut c_void, x: i32, y: i32, w: i32, h: i32, o: *mut c_void, ox: i32, oy: i32, op: u32) -> i32;
        fn GdiFlush() -> i32;
        fn DeleteDC(dc: *mut c_void) -> i32;
        fn DeleteObject(o: *mut c_void) -> i32;
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GlobalMemoryStatusEx(m: *mut Memoria) -> i32;
    }

    /// BITMAPINFO com uma cor na tabela, que não é usada em 32 bits.
    #[repr(C)]
    struct Cabecalho {
        tam: u32,
        larg: i32,
        alt: i32,
        planos: u16,
        bits: u16,
        resto: [u32; 7],
    }

    /// MEMORYSTATUSEX: o tamanho, a porcentagem em uso e sete medidas em bytes, com o total na primeira.
    #[repr(C)]
    struct Memoria {
        tam: u32,
        uso: u32,
        medidas: [u64; 7],
    }

    /// RECT.
    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct Caixa {
        esq: i32,
        alto: i32,
        dir: i32,
        pe: i32,
    }

    /// TRACKMOUSEEVENT.
    #[repr(C)]
    struct Seguir {
        tam: u32,
        modo: u32,
        janela: *mut c_void,
        espera: u32,
    }

    /// APPBARDATA.
    #[repr(C)]
    struct BarraDeTarefas {
        tam: u32,
        janela: *mut c_void,
        aviso: u32,
        borda: u32,
        caixa: Caixa,
        dado: isize,
    }

    type Procedimento = unsafe extern "system" fn(*mut c_void, u32, usize, isize) -> isize;
    #[link(name = "shell32")]
    unsafe extern "system" {
        fn ShellExecuteW(janela: *mut c_void, acao: *const u16, arquivo: *const u16, dados: *const u16, pasta: *const u16, modo: i32) -> isize;
        fn SHChangeNotify(o_que: i32, como: u32, a: *const c_void, b: *const c_void);
        fn SHAppBarMessage(o_que: u32, dados: *mut BarraDeTarefas) -> usize;
    }
    #[link(name = "user32")]
    unsafe extern "system" {
        fn AllowSetForegroundWindow(processo: u32) -> i32;
        fn SetForegroundWindow(janela: *mut c_void) -> i32;
        fn SetWindowLongPtrW(janela: *mut c_void, qual: i32, valor: isize) -> isize;
        fn CallWindowProcW(antes: isize, janela: *mut c_void, m: u32, w: usize, l: isize) -> isize;
        fn GetWindowRect(janela: *mut c_void, c: *mut Caixa) -> i32;
        fn GetClientRect(janela: *mut c_void, c: *mut Caixa) -> i32;
        fn SetWindowPos(janela: *mut c_void, atras: *mut c_void, x: i32, y: i32, w: i32, h: i32, como: u32) -> i32;
        fn IsZoomed(janela: *mut c_void) -> i32;
        fn GetDpiForWindow(janela: *mut c_void) -> u32;
        fn GetSystemMetricsForDpi(qual: i32, dpi: u32) -> i32;
        fn PostMessageW(janela: *mut c_void, m: u32, w: usize, l: isize) -> i32;
        fn SendMessageW(janela: *mut c_void, m: u32, w: usize, l: isize) -> isize;
        fn TrackMouseEvent(s: *mut Seguir) -> i32;
        fn GetWindowLongPtrW(janela: *mut c_void, qual: i32) -> isize;
        fn GetSystemMenu(janela: *mut c_void, desfazer: i32) -> *mut c_void;
        fn EnableMenuItem(menu: *mut c_void, item: u32, como: u32) -> i32;
        fn TrackPopupMenu(menu: *mut c_void, como: u32, x: i32, y: i32, zero: i32, janela: *mut c_void, nada: *const c_void) -> i32;
    }

    fn largo(s: impl AsRef<OsStr>) -> Vec<u16> {
        s.as_ref().encode_wide().chain([0]).collect()
    }

    const HKEY_CURRENT_USER: isize = 0x8000_0001u32 as i32 as isize;
    /// O nome do Documentos no registro, só para este usuário.
    const TIPO: &str = "Software\\Classes\\Documentos.Arquivo";
    const PROGRAMA: &str = "Software\\Classes\\Applications\\documentos.exe";

    /// O comando que abre um arquivo com esta cópia do programa.
    fn comando() -> Option<String> {
        Some(format!("\"{}\" \"%1\"", std::env::current_exe().ok()?.display()))
    }

    fn ler_registro(sub: &str) -> Option<String> {
        const RRF_RT_REG_SZ: u32 = 2;
        let sub = largo(sub);
        let mut b = vec![0u16; 2048];
        let mut tam = (b.len() * 2) as u32;
        // SAFETY: o texto termina em zero e o destino tem os bytes que [tam] diz.
        let r = unsafe {
            RegGetValueW(HKEY_CURRENT_USER, sub.as_ptr(), std::ptr::null(), RRF_RT_REG_SZ, std::ptr::null_mut(), b.as_mut_ptr().cast(), &mut tam)
        };
        let n = b.iter().position(|c| *c == 0)?;
        (r == 0).then(|| String::from_utf16_lossy(&b[..n]))
    }

    /// [nome] vazio é o valor padrão da chave.
    fn gravar_registro(sub: &str, nome: &str, valor: &str) -> std::io::Result<()> {
        const REG_SZ: u32 = 1;
        let (sub, nome, valor) = (largo(sub), largo(nome), largo(valor));
        // SAFETY: os textos terminam em zero e o tamanho é o de [valor] em bytes.
        let r = unsafe {
            RegSetKeyValueW(HKEY_CURRENT_USER, sub.as_ptr(), nome.as_ptr(), REG_SZ, valor.as_ptr().cast(), (valor.len() * 2) as u32)
        };
        if r == 0 { Ok(()) } else { Err(std::io::Error::from_raw_os_error(r)) }
    }

    fn avisar_o_explorer() {
        const SHCNE_ASSOCCHANGED: i32 = 0x0800_0000;
        // SAFETY: este aviso não usa os dois endereços.
        unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED, 0, std::ptr::null(), std::ptr::null()) };
    }

    /// Se o Documentos está no "Abrir com", e se é esta cópia que está lá. Nada, se o sistema não tem essa lista.
    pub fn no_abrir_com() -> Option<(bool, bool)> {
        let c = ler_registro(&format!("{TIPO}\\shell\\open\\command"));
        Some((c.is_some(), c.is_some() && c == comando()))
    }

    /// Acrescenta o programa ao "Abrir com" destes tipos. Não muda o programa padrão de nenhum deles.
    pub fn entrar_no_abrir_com(tipos: &[&str]) -> std::io::Result<()> {
        let c = comando().ok_or(std::io::ErrorKind::NotFound)?;
        for chave in [TIPO, PROGRAMA] {
            gravar_registro(chave, "FriendlyAppName", "Documentos")?;
            gravar_registro(&format!("{chave}\\shell\\open\\command"), "", &c)?;
        }
        for t in tipos {
            gravar_registro(&format!("Software\\Classes\\.{t}\\OpenWithProgids"), "Documentos.Arquivo", "")?;
            gravar_registro(&format!("{PROGRAMA}\\SupportedTypes"), &format!(".{t}"), "")?;
        }
        avisar_o_explorer();
        Ok(())
    }

    pub fn sair_do_abrir_com(tipos: &[&str]) {
        let nome = largo("Documentos.Arquivo");
        for t in tipos {
            let sub = largo(format!("Software\\Classes\\.{t}\\OpenWithProgids"));
            // SAFETY: os textos terminam em zero. Só o nosso valor é apagado, e não a chave, que pode ter outros programas.
            unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, sub.as_ptr(), nome.as_ptr()) };
        }
        for chave in [TIPO, PROGRAMA] {
            let sub = largo(chave);
            // SAFETY: o texto termina em zero, e as duas chaves são só deste programa.
            unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, sub.as_ptr()) };
        }
        avisar_o_explorer();
    }

    pub fn escuro() -> bool {
        const RRF_RT_REG_DWORD: u32 = 0x10;
        let (sub, nome) = (largo("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"), largo("AppsUseLightTheme"));
        let (mut claro, mut tam) = (1u32, 4u32);
        // SAFETY: os textos terminam em zero e o destino tem os 4 bytes que [tam] diz.
        let r = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                sub.as_ptr(),
                nome.as_ptr(),
                RRF_RT_REG_DWORD,
                std::ptr::null_mut(),
                (&raw mut claro).cast(),
                &mut tam,
            )
        };
        r == 0 && claro == 0
    }

    /// Os tons da cor de destaque, do mais claro ao mais escuro. O quarto é a cor escolhida em Personalização, Cores.
    pub fn tons() -> Option<[u32; 7]> {
        const RRF_RT_REG_BINARY: u32 = 8;
        let (sub, nome) = (largo("Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Accent"), largo("AccentPalette"));
        let (mut v, mut tam) = ([0u8; 32], 32u32);
        // SAFETY: os textos terminam em zero e o destino tem os 32 bytes que [tam] diz.
        let r = unsafe {
            RegGetValueW(HKEY_CURRENT_USER, sub.as_ptr(), nome.as_ptr(), RRF_RT_REG_BINARY, std::ptr::null_mut(), v.as_mut_ptr().cast(), &mut tam)
        };
        (r == 0 && tam >= 28).then(|| std::array::from_fn(|i| u32::from(v[4 * i]) << 16 | u32::from(v[4 * i + 1]) << 8 | u32::from(v[4 * i + 2])))
    }

    /// A memória do computador, em MB.
    pub fn memoria() -> Option<u64> {
        let mut m = Memoria { tam: size_of::<Memoria>() as u32, uso: 0, medidas: [0; 7] };
        // SAFETY: a estrutura diz o próprio tamanho.
        (unsafe { GlobalMemoryStatusEx(&mut m) } != 0).then_some(m.medidas[0] >> 20)
    }

    // ---------- Moldura ----------

    /// O procedimento do FLTK, que recebe tudo que a moldura não trata.
    static ANTES: AtomicIsize = AtomicIsize::new(0);
    /// O menu da janela, do Alt+Espaço e do botão direito na barra de título.
    static MENU: AtomicIsize = AtomicIsize::new(0);
    /// O mouse está no botão de maximizar. Ali quem recebe o mouse é o Windows, que mostra os modelos de encaixe.
    static NO_MAXIMIZAR: AtomicBool = AtomicBool::new(false);
    /// Um clique na barra de título, que não chega ao programa.
    static NA_BARRA: AtomicBool = AtomicBool::new(false);
    static ZONAS: Mutex<Zonas> = Mutex::new(Zonas { barra: 0, botoes: Vec::new(), maximizar: [0; 4] });

    struct Zonas {
        barra: i32,
        botoes: Vec<[i32; 4]>,
        maximizar: [i32; 4],
    }

    const WM_NCCALCSIZE: u32 = 0x83;
    const WM_NCHITTEST: u32 = 0x84;
    const HTCLIENT: isize = 1;
    const HTCAPTION: isize = 2;
    const HTMAXBUTTON: isize = 9;
    const HTTOP: isize = 12;

    fn tem(r: &[i32; 4], x: i32, y: i32) -> bool {
        x >= r[0] && x < r[0] + r[2] && y >= r[1] && y < r[1] + r[3]
    }

    /// A borda de redimensionar, que na janela maximizada sobra para fora da tela.
    fn borda(janela: *mut c_void) -> i32 {
        const SM_CYSIZEFRAME: i32 = 33;
        const SM_CXPADDEDBORDER: i32 = 92;
        // SAFETY: a janela existe; as outras duas só recebem números.
        unsafe {
            let dpi = GetDpiForWindow(janela);
            GetSystemMetricsForDpi(SM_CYSIZEFRAME, dpi) + GetSystemMetricsForDpi(SM_CXPADDEDBORDER, dpi)
        }
    }

    /// A barra de tarefas some sozinha: a janela maximizada deixa uma beirada para ela aparecer.
    fn tarefas_escondida() -> bool {
        const ABM_GETSTATE: u32 = 4;
        let mut d = BarraDeTarefas { tam: size_of::<BarraDeTarefas>() as u32, janela: std::ptr::null_mut(), aviso: 0, borda: 0, caixa: Caixa::default(), dado: 0 };
        // SAFETY: a estrutura diz o próprio tamanho.
        unsafe { SHAppBarMessage(ABM_GETSTATE, &mut d) & 1 == 1 }
    }

    /// Mostra o menu da janela neste ponto da tela e faz o que a pessoa escolher.
    fn abrir_menu(janela: *mut c_void, x: i32, y: i32) {
        const WM_SYSCOMMAND: u32 = 0x112;
        const TPM_RETURNCMD: u32 = 0x100;
        const MF_GRAYED: u32 = 1;
        let menu = MENU.load(Ordering::Relaxed) as *mut c_void;
        // SAFETY: a janela existe, e um menu nulo ou desfeito só faz as chamadas devolverem erro.
        unsafe {
            let maior = IsZoomed(janela) != 0;
            // Restaurar, mover, tamanho e maximizar
            for (item, vale) in [(0xF120, maior), (0xF010, !maior), (0xF000, !maior), (0xF030, !maior)] {
                EnableMenuItem(menu, item, if vale { 0 } else { MF_GRAYED });
            }
            let qual = TrackPopupMenu(menu, TPM_RETURNCMD, x, y, 0, janela, std::ptr::null());
            if qual != 0 {
                PostMessageW(janela, WM_SYSCOMMAND, qual as usize, 0);
            }
        }
    }

    /// Trata o que faz a barra de título ser do programa e passa o resto para o FLTK.
    unsafe extern "system" fn moldura(j: *mut c_void, m: u32, w: usize, l: isize) -> isize {
        const WM_GETMINMAXINFO: u32 = 0x24;
        const WM_NCMOUSEMOVE: u32 = 0xA0;
        const WM_NCLBUTTONDOWN: u32 = 0xA1;
        const WM_NCLBUTTONUP: u32 = 0xA2;
        const WM_NCLBUTTONDBLCLK: u32 = 0xA3;
        const WM_NCRBUTTONUP: u32 = 0xA5;
        const WM_NCMOUSELEAVE: u32 = 0x2A2;
        const WM_SYSKEYDOWN: u32 = 0x104;
        const WM_SYSCHAR: u32 = 0x106;
        const ESPACO: usize = 0x20;
        const F4: usize = 0x73;
        const WM_SYSCOMMAND: u32 = 0x112;
        const WM_MOUSEMOVE: u32 = 0x200;
        // SAFETY: os argumentos são os que o Windows mandou para esta janela.
        let passar = || unsafe { CallWindowProcW(ANTES.load(Ordering::Relaxed), j, m, w, l) };
        match m {
            WM_NCCALCSIZE if w != 0 => {
                // SAFETY: com `w` diferente de zero, `l` aponta para três RECT, e o primeiro é o da janela.
                let c = unsafe { &mut *(l as *mut Caixa) };
                let alto = c.alto;
                passar();
                // As bordas dos lados e de baixo ficam com o Windows; a de cima, com a barra de título, é do programa
                c.alto = alto;
                // SAFETY: a janela existe.
                if unsafe { IsZoomed(j) } != 0 {
                    c.alto += borda(j);
                    if tarefas_escondida() {
                        c.pe -= 2;
                    }
                }
                0
            }
            WM_NCHITTEST => {
                const HTLEFT: isize = 10;
                const HTBOTTOMRIGHT: isize = 17;
                const HTTOPLEFT: isize = 13;
                let r = passar();
                let (mut c, mut dentro) = (Caixa::default(), Caixa::default());
                // SAFETY: a janela existe e os destinos são RECT.
                let maior = unsafe {
                    GetWindowRect(j, &mut c);
                    GetClientRect(j, &mut dentro);
                    IsZoomed(j) != 0
                };
                let b = borda(j);
                let lado = (c.dir - c.esq - dentro.dir) / 2;
                let (x, y) = ((l & 0xFFFF) as u16 as i16 as i32 - c.esq - lado, (l >> 16 & 0xFFFF) as u16 as i16 as i32 - c.alto - if maior { b } else { 0 });
                if (HTLEFT..=HTBOTTOMRIGHT).contains(&r) && r != HTTOP {
                    return r;
                }
                let Ok(z) = ZONAS.lock() else { return r };
                if !maior && y < b / 2 {
                    return if x < 2 * b { HTTOPLEFT } else if x > dentro.dir - 2 * b { HTTOPLEFT + 1 } else { HTTOP };
                }
                if tem(&z.maximizar, x, y) {
                    HTMAXBUTTON
                } else if y >= z.barra || z.botoes.iter().any(|b| tem(b, x, y)) {
                    HTCLIENT
                } else {
                    HTCAPTION
                }
            }
            WM_NCMOUSEMOVE => {
                let sim = w as isize == HTMAXBUTTON;
                if sim && !NO_MAXIMIZAR.load(Ordering::Relaxed) {
                    const TME_LEAVE: u32 = 2;
                    const TME_NONCLIENT: u32 = 0x10;
                    let mut s = Seguir { tam: size_of::<Seguir>() as u32, modo: TME_LEAVE | TME_NONCLIENT, janela: j, espera: 0 };
                    // SAFETY: a estrutura diz o próprio tamanho e a janela existe.
                    unsafe { TrackMouseEvent(&mut s) };
                }
                NO_MAXIMIZAR.store(sim, Ordering::Relaxed);
                if sim { 0 } else { passar() }
            }
            WM_NCMOUSELEAVE | WM_MOUSEMOVE => {
                NO_MAXIMIZAR.store(false, Ordering::Relaxed);
                passar()
            }
            WM_NCLBUTTONDOWN if w as isize != HTMAXBUTTON => {
                NA_BARRA.store(true, Ordering::Relaxed);
                passar()
            }
            // O Windows desenharia o botão antigo por cima do nosso
            WM_NCLBUTTONDOWN | WM_NCLBUTTONDBLCLK if w as isize == HTMAXBUTTON => 0,
            WM_NCLBUTTONUP if w as isize == HTMAXBUTTON => {
                botao(j, Botao::Maximizar);
                0
            }
            WM_NCRBUTTONUP if w as isize == HTCAPTION => {
                abrir_menu(j, (l & 0xFFFF) as u16 as i16 as i32, (l >> 16 & 0xFFFF) as u16 as i16 as i32);
                0
            }
            WM_SYSKEYDOWN if w == ESPACO => {
                let mut c = Caixa::default();
                // SAFETY: a janela existe e o destino é RECT.
                unsafe { GetWindowRect(j, &mut c) };
                let b = borda(j);
                abrir_menu(j, c.esq + b, c.alto + b + ZONAS.lock().map_or(0, |z| z.barra));
                0
            }
            // Sem o menu do Windows na janela, ele não fecha mais sozinho
            WM_SYSKEYDOWN if w == F4 => {
                botao(j, Botao::Fechar);
                0
            }
            WM_SYSCOMMAND if w & 0xFFF0 == 0xF060 => {
                botao(j, Botao::Fechar);
                0
            }
            // A letra da mesma tecla, que faria o Windows apitar
            WM_SYSCHAR if w == ESPACO => 0,
            WM_GETMINMAXINFO => {
                let r = passar();
                const SM_CYCAPTION: i32 = 4;
                // SAFETY: `l` aponta para um MINMAXINFO, que são cinco pares de inteiros; o quarto é o menor tamanho.
                unsafe {
                    // O FLTK soma a barra de título do Windows, que não existe mais
                    (*(l as *mut [[i32; 2]; 5]))[3][1] -= GetSystemMetricsForDpi(SM_CYCAPTION, GetDpiForWindow(j)) + borda(j);
                }
                r
            }
            _ => passar(),
        }
    }

    /// Tira a barra de título do Windows e deixa a parte do programa com [w] por [h]. As bordas continuam redimensionando.
    pub fn assumir_moldura(janela: *mut c_void, w: i32, h: i32) -> bool {
        const GWLP_WNDPROC: i32 = -4;
        const GWL_STYLE: i32 = -16;
        const WS_SYSMENU: isize = 0x0008_0000;
        // SAFETY: a janela existe e é deste programa; `moldura` vive até o fim e passa adiante o que não trata.
        unsafe {
            let antes = GetWindowLongPtrW(janela, GWLP_WNDPROC);
            if antes == 0 {
                return false;
            }
            ANTES.store(antes, Ordering::Relaxed);
            SetWindowLongPtrW(janela, GWLP_WNDPROC, moldura as Procedimento as usize as isize);
            // Com este estilo o Windows desenha os botões dele atrás dos nossos, e o Mica deixa os dois aparecerem
            MENU.store(GetSystemMenu(janela, 0) as isize, Ordering::Relaxed);
            SetWindowLongPtrW(janela, GWL_STYLE, GetWindowLongPtrW(janela, GWL_STYLE) & !WS_SYSMENU);
            const SWP_NOSIZE_NOMOVE_NOZORDER_NOACTIVATE_FRAMECHANGED: u32 = 0x37;
            SetWindowPos(janela, std::ptr::null_mut(), 0, 0, 0, 0, SWP_NOSIZE_NOMOVE_NOZORDER_NOACTIVATE_FRAMECHANGED);
        }
        tamanho(janela, w, h);
        true
    }

    /// Deixa a parte do programa com [w] por [h], em pontos reais.
    pub fn tamanho(janela: *mut c_void, w: i32, h: i32) {
        let (mut fora, mut dentro) = (Caixa::default(), Caixa::default());
        const SWP_NOMOVE_NOZORDER_NOACTIVATE: u32 = 0x16;
        // SAFETY: a janela existe e os destinos são RECT.
        unsafe {
            GetWindowRect(janela, &mut fora);
            GetClientRect(janela, &mut dentro);
            let (bw, bh) = (fora.dir - fora.esq - dentro.dir, fora.pe - fora.alto - dentro.pe);
            SetWindowPos(janela, std::ptr::null_mut(), 0, 0, w + bw, h + bh, SWP_NOMOVE_NOZORDER_NOACTIVATE);
        }
    }

    /// O que na barra de título recebe o clique, em pontos reais. O resto da altura [barra] arrasta a janela.
    pub fn zonas(barra: i32, botoes: Vec<[i32; 4]>, maximizar: [i32; 4]) {
        if let Ok(mut z) = ZONAS.lock() {
            *z = Zonas { barra, botoes, maximizar };
        }
    }

    pub fn no_maximizar() -> bool {
        NO_MAXIMIZAR.load(Ordering::Relaxed)
    }

    /// Se a barra de título foi clicada desde a última pergunta.
    pub fn clicou_na_barra() -> bool {
        NA_BARRA.swap(false, Ordering::Relaxed)
    }

    /// O pedido vai para a fila: o Windows muda a janela depois que o programa terminar o que está fazendo.
    pub fn botao(janela: *mut c_void, b: Botao) {
        const WM_CLOSE: u32 = 0x10;
        const WM_SYSCOMMAND: u32 = 0x112;
        let (m, qual) = match b {
            Botao::Minimizar => (WM_SYSCOMMAND, 0xF020),
            // SAFETY: a janela existe.
            Botao::Maximizar => (WM_SYSCOMMAND, if unsafe { IsZoomed(janela) } != 0 { 0xF120 } else { 0xF030 }),
            Botao::Fechar => (WM_CLOSE, 0),
        };
        // SAFETY: a janela existe.
        unsafe { PostMessageW(janela, m, qual, 0) };
    }

    /// O que o Windows acha que existe num ponto da janela, para o autoteste.
    pub fn o_que_ha_em(janela: *mut c_void, x: i32, y: i32) -> &'static str {
        let (mut fora, mut dentro) = (Caixa::default(), Caixa::default());
        // SAFETY: a janela existe e os destinos são RECT.
        let r = unsafe {
            GetWindowRect(janela, &mut fora);
            GetClientRect(janela, &mut dentro);
            let lado = (fora.dir - fora.esq - dentro.dir) / 2;
            let cima = if IsZoomed(janela) != 0 { borda(janela) } else { 0 };
            let (x, y) = (fora.esq + lado + x, fora.alto + cima + y);
            SendMessageW(janela, WM_NCHITTEST, 0, (y as u16 as isize) << 16 | x as u16 as isize)
        };
        match r {
            HTCLIENT => "programa",
            HTCAPTION => "barra",
            HTMAXBUTTON => "maximizar",
            10 => "borda esquerda",
            11 => "borda direita",
            HTTOP => "borda de cima",
            13 | 14 => "canto de cima",
            15 => "borda de baixo",
            16 | 17 => "canto de baixo",
            _ => "outra coisa",
        }
    }

    // ---------- Cores da moldura e Mica ----------

    fn atributo(janela: *mut c_void, qual: u32, v: u32) -> bool {
        // SAFETY: a janela existe e o valor tem 4 bytes. Um Windows que não conhece o atributo só devolve erro.
        unsafe { DwmSetWindowAttribute(janela, qual, (&raw const v).cast(), 4) >= 0 }
    }

    /// Este Windows conhece o Mica: do 11 22H2 em diante.
    pub fn tem_mica(janela: *mut c_void) -> bool {
        atributo(janela, 38, 1)
    }

    /// Põe a moldura no tema e, se pedido e possível, o Mica atrás da janela. Devolve se ele ficou ligado.
    pub fn vestir(janela: *mut c_void, escuro: bool, mica: bool, fundo: u32) -> bool {
        const DWMWA_USE_IMMERSIVE_DARK_MODE: u32 = 20;
        const DWMWA_CAPTION_COLOR: u32 = 35;
        const DWMWA_SYSTEMBACKDROP_TYPE: u32 = 38;
        // Nas primeiras versões do Windows 10 a barra escura era o 19
        if !atributo(janela, DWMWA_USE_IMMERSIVE_DARK_MODE, escuro.into()) {
            atributo(janela, 19, escuro.into());
        }
        // Material de fundo, do Windows 11 22H2 em diante: 2 é o Mica e 1 é nenhum
        let ligou = atributo(janela, DWMWA_SYSTEMBACKDROP_TYPE, if mica { 2 } else { 1 }) && mica;
        // O Windows guarda a cor ao contrário: azul, verde e vermelho. A especial deixa o Mica aparecer.
        let cor = (fundo & 0xFF) << 16 | fundo & 0xFF00 | fundo >> 16 & 0xFF;
        atributo(janela, DWMWA_CAPTION_COLOR, if ligou { 0xFFFF_FFFE } else { cor });
        // Margens negativas valem para a janela inteira; onde o programa pinta uma cor opaca, o Mica não aparece
        let m = [if ligou { -1 } else { 0 }; 4];
        // SAFETY: a estrutura MARGINS são quatro inteiros.
        let estendeu = unsafe { DwmExtendFrameIntoClientArea(janela, &m) } >= 0;
        ligou && estendeu
    }

    /// Passa o que a janela acabou de desenhar para a forma que deixa o Mica aparecer: o GDI não grava transparência.
    pub fn passar_vidro(dc: *mut c_void, w: i32, h: i32, opacas: &[[i32; 4]], raio: f32, fundo: u32) {
        const SRCCOPY: u32 = 0x00CC_0020;
        if w <= 0 || h <= 0 {
            return;
        }
        let b = Cabecalho { tam: 40, larg: w, alt: -h, planos: 1, bits: 32, resto: [0; 7] };
        let mut pontos: *mut c_void = std::ptr::null_mut();
        // SAFETY: a seção criada tem w x h x 4 bytes e só se mexe dentro disso; os objetos são desfeitos no fim.
        unsafe {
            let mem = CreateCompatibleDC(dc);
            if mem.is_null() {
                return;
            }
            let bmp = CreateDIBSection(dc, &b, 0, &mut pontos, std::ptr::null_mut(), 0);
            if !bmp.is_null() && !pontos.is_null() {
                let velho = SelectObject(mem, bmp);
                if BitBlt(mem, 0, 0, w, h, dc, 0, 0, SRCCOPY) != 0 {
                    GdiFlush();
                    let px = std::slice::from_raw_parts_mut(pontos.cast::<u8>(), w as usize * h as usize * 4);
                    guardado::aparencia::vidro(px, w, opacas, raio, fundo);
                    BitBlt(dc, 0, 0, w, h, mem, 0, 0, SRCCOPY);
                }
                SelectObject(mem, velho);
                DeleteObject(bmp);
            }
            DeleteDC(mem);
        }
    }

    pub fn abrir_fora(alvo: &OsStr) -> bool {
        let (acao, alvo) = (largo("open"), largo(alvo));
        const SW_SHOWNORMAL: i32 = 1;
        // SAFETY: os textos terminam em zero e os outros endereços podem ser nulos.
        let r = unsafe {
            ShellExecuteW(std::ptr::null_mut(), acao.as_ptr(), alvo.as_ptr(), std::ptr::null(), std::ptr::null(), SW_SHOWNORMAL)
        };
        r > 32
    }

    /// Deixa a janela que já está aberta passar para a frente deste programa.
    pub fn dar_a_vez() {
        // SAFETY: só recebe um número; este quer dizer "qualquer programa".
        unsafe { AllowSetForegroundWindow(u32::MAX) };
    }

    pub fn para_a_frente(janela: *mut c_void) {
        // SAFETY: a janela existe.
        unsafe { SetForegroundWindow(janela) };
    }
}

#[cfg(not(windows))]
mod sistema {
    use std::ffi::{OsStr, c_void};

    pub fn escuro() -> bool {
        false
    }
    pub fn tons() -> Option<[u32; 7]> {
        None
    }
    pub fn memoria() -> Option<u64> {
        None
    }
    /// Fora do Windows, a barra de título é a do sistema e as abas ficam embaixo dela.
    pub fn assumir_moldura(_: *mut c_void, _: i32, _: i32) -> bool {
        false
    }
    pub fn zonas(_: i32, _: Vec<[i32; 4]>, _: [i32; 4]) {}
    pub fn no_maximizar() -> bool {
        false
    }
    pub fn clicou_na_barra() -> bool {
        false
    }
    pub fn botao(_: *mut c_void, _: super::Botao) {}
    pub fn tamanho(_: *mut c_void, _: i32, _: i32) {}
    pub fn o_que_ha_em(_: *mut c_void, _: i32, _: i32) -> &'static str {
        ""
    }
    pub fn tem_mica(_: *mut c_void) -> bool {
        false
    }
    pub fn passar_vidro(_: *mut c_void, _: i32, _: i32, _: &[[i32; 4]], _: f32, _: u32) {}
    pub fn vestir(_: *mut c_void, _: bool, _: bool, _: u32) -> bool {
        false
    }
    pub fn abrir_fora(alvo: &OsStr) -> bool {
        std::process::Command::new("xdg-open").arg(alvo).spawn().is_ok()
    }
    pub fn dar_a_vez() {}
    pub fn para_a_frente(_: *mut c_void) {}
    pub fn no_abrir_com() -> Option<(bool, bool)> {
        None
    }
    pub fn entrar_no_abrir_com(_: &[&str]) -> std::io::Result<()> {
        Ok(())
    }
    pub fn sair_do_abrir_com(_: &[&str]) {}
}

pub use sistema::*;
