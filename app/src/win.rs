// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Yago Roberto Reis Costa
//! O que só o Windows sabe: o tema, a cor da barra de título e abrir um arquivo no programa dele.

#[cfg(windows)]
mod sistema {
    use std::ffi::{OsStr, c_void};
    use std::os::windows::ffi::OsStrExt;

    #[link(name = "advapi32")]
    unsafe extern "system" {
        fn RegGetValueW(chave: isize, sub: *const u16, valor: *const u16, tipos: u32, tipo: *mut u32, dados: *mut c_void, tam: *mut u32) -> i32;
    }
    #[link(name = "dwmapi")]
    unsafe extern "system" {
        fn DwmSetWindowAttribute(janela: *mut c_void, qual: u32, valor: *const c_void, tam: u32) -> i32;
    }
    #[link(name = "shell32")]
    unsafe extern "system" {
        fn ShellExecuteW(janela: *mut c_void, acao: *const u16, arquivo: *const u16, dados: *const u16, pasta: *const u16, modo: i32) -> isize;
    }
    #[link(name = "user32")]
    unsafe extern "system" {
        fn AllowSetForegroundWindow(processo: u32) -> i32;
        fn SetForegroundWindow(janela: *mut c_void) -> i32;
    }

    fn largo(s: impl AsRef<OsStr>) -> Vec<u16> {
        s.as_ref().encode_wide().chain([0]).collect()
    }

    pub fn escuro() -> bool {
        const HKEY_CURRENT_USER: isize = 0x8000_0001u32 as i32 as isize;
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

    pub fn barra_de_titulo(janela: *mut c_void, escura: bool) {
        const DWMWA_USE_IMMERSIVE_DARK_MODE: u32 = 20;
        let v = i32::from(escura);
        // SAFETY: a janela existe e o valor é um BOOL de 4 bytes. Num Windows antigo a chamada só devolve erro.
        unsafe { DwmSetWindowAttribute(janela, DWMWA_USE_IMMERSIVE_DARK_MODE, (&raw const v).cast(), 4) };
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
    pub fn barra_de_titulo(_: *mut c_void, _: bool) {}
    pub fn abrir_fora(alvo: &OsStr) -> bool {
        std::process::Command::new("xdg-open").arg(alvo).spawn().is_ok()
    }
    pub fn dar_a_vez() {}
    pub fn para_a_frente(_: *mut c_void) {}
}

pub use sistema::*;
