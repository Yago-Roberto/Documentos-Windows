// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Yago Roberto Reis Costa
//! O que só o Windows sabe: o tema, a cor da barra de título, abrir um arquivo no programa dele e a lista do "Abrir com".

#[cfg(windows)]
mod sistema {
    use std::ffi::{OsStr, c_void};
    use std::os::windows::ffi::OsStrExt;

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
    }
    #[link(name = "shell32")]
    unsafe extern "system" {
        fn ShellExecuteW(janela: *mut c_void, acao: *const u16, arquivo: *const u16, dados: *const u16, pasta: *const u16, modo: i32) -> isize;
        fn SHChangeNotify(o_que: i32, como: u32, a: *const c_void, b: *const c_void);
    }
    #[link(name = "user32")]
    unsafe extern "system" {
        fn AllowSetForegroundWindow(processo: u32) -> i32;
        fn SetForegroundWindow(janela: *mut c_void) -> i32;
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

    /// Pinta a barra de título com as cores do programa. No Windows 10 só dá para escolher entre clara e escura.
    pub fn barra_de_titulo(janela: *mut c_void, escura: bool, fundo: u32, texto: u32) {
        const DWMWA_USE_IMMERSIVE_DARK_MODE: u32 = 20;
        const DWMWA_CAPTION_COLOR: u32 = 35;
        const DWMWA_TEXT_COLOR: u32 = 36;
        // O Windows guarda as cores ao contrário: azul, verde e vermelho
        let cor = |c: u32| (c & 0xFF) << 16 | c & 0xFF00 | c >> 16 & 0xFF;
        for (qual, v) in [(DWMWA_USE_IMMERSIVE_DARK_MODE, u32::from(escura)), (DWMWA_CAPTION_COLOR, cor(fundo)), (DWMWA_TEXT_COLOR, cor(texto))] {
            // SAFETY: a janela existe e os valores têm 4 bytes. Um Windows que não conhece o atributo só devolve erro.
            let r = unsafe { DwmSetWindowAttribute(janela, qual, (&raw const v).cast(), 4) };
            if r != 0 {
                eprintln!("barra de título: atributo {qual}, {r:#x}");
            }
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
    pub fn barra_de_titulo(_: *mut c_void, _: bool, _: u32, _: u32) {}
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
