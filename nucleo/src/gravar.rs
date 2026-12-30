// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Yago Roberto Reis Costa
//! Gravação segura: o arquivo só aparece no lugar dele depois de pronto.

use std::fs::{self, File, OpenOptions};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::SystemTime;

use crate::arquivo::livre;
use crate::{Erro, aviso};

/// Explica um erro de disco para a pessoa.
pub(crate) fn explicar(e: std::io::Error) -> Erro {
    // 32 e 33 são os avisos do Windows de que outro programa está com o arquivo aberto
    let em_uso = cfg!(windows) && matches!(e.raw_os_error(), Some(32 | 33));
    Erro::Aviso(match e.kind() {
        _ if em_uso => "Outro programa está usando este arquivo. Feche-o ou use Salvar como.".into(),
        ErrorKind::PermissionDenied | ErrorKind::ReadOnlyFilesystem => {
            "Não é possível gravar aqui: o arquivo está em uso ou protegido, ou a pasta não aceita gravação. Use Salvar como.".into()
        }
        ErrorKind::StorageFull => "Não há espaço no disco.".into(),
        ErrorKind::NotFound => "A pasta não existe mais.".into(),
        _ => return e.into(),
    })
}

/// Arquivo provisório que some sozinho se não for usado.
struct Provisorio(PathBuf);

impl Provisorio {
    /// Fica na mesma pasta, para a troca de nome não precisar copiar nada.
    fn perto(destino: &Path) -> Result<Self, Erro> {
        static VEZ: AtomicU32 = AtomicU32::new(0);
        loop {
            let n = VEZ.fetch_add(1, Ordering::Relaxed);
            let p = destino.with_file_name(format!("~documentos {}-{n}.tmp", std::process::id()));
            match OpenOptions::new().write(true).create_new(true).open(&p) {
                Ok(_) => return Ok(Provisorio(p)),
                Err(e) if e.kind() == ErrorKind::AlreadyExists => {}
                Err(e) => return Err(explicar(e)),
            }
        }
    }

    fn escrever(&self, f: impl FnOnce(&Path) -> Result<(), Erro>) -> Result<(), Erro> {
        f(&self.0)?;
        // Sem isto, uma queda de energia logo depois da troca deixaria um arquivo vazio
        OpenOptions::new().write(true).open(&self.0).and_then(|a| a.sync_all()).map_err(explicar)
    }
}

impl Drop for Provisorio {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

/// Troca o conteúdo de [destino] pelo que [escrever] gravar. Se algo falhar, o arquivo antigo fica como estava.
pub fn substituir(destino: &Path, escrever: impl FnOnce(&Path) -> Result<(), Erro>) -> Result<(), Erro> {
    // Um atalho para o arquivo continua atalho: quem muda é o arquivo de verdade
    let destino = &fs::canonicalize(destino).unwrap_or_else(|_| destino.to_path_buf());
    if fs::metadata(destino).is_ok_and(|m| m.permissions().readonly()) {
        return aviso("Este arquivo é só para leitura. Use Salvar como.");
    }
    let t = Provisorio::perto(destino)?;
    t.escrever(escrever)?;
    if let Ok(m) = fs::metadata(destino) {
        let _ = fs::set_permissions(&t.0, m.permissions());
    }
    fs::rename(&t.0, destino).map_err(explicar)
}

/// Grava um arquivo novo e devolve onde ele ficou. Se já existe um com este nome, o novo vira "nome (2)".
pub fn novo(destino: &Path, escrever: impl FnOnce(&Path) -> Result<(), Erro>) -> Result<PathBuf, Erro> {
    let t = Provisorio::perto(destino)?;
    t.escrever(escrever)?;
    loop {
        // Criar o arquivo vazio garante que ninguém pega este nome entre a pergunta e a troca
        let p = livre(destino);
        match File::create_new(&p) {
            Ok(_) => {
                return match fs::rename(&t.0, &p) {
                    Ok(()) => Ok(p),
                    Err(e) => {
                        let _ = fs::remove_file(&p);
                        Err(explicar(e))
                    }
                };
            }
            Err(e) if e.kind() == ErrorKind::AlreadyExists => {}
            Err(e) => return Err(explicar(e)),
        }
    }
}

/// Como o arquivo estava no disco, para saber se outro programa mexeu nele.
#[derive(Debug, Clone, PartialEq)]
pub struct Marca(Option<(u64, Option<SystemTime>)>);

impl Marca {
    pub fn de(p: &Path) -> Self {
        Marca(fs::metadata(p).ok().map(|m| (m.len(), m.modified().ok())))
    }
}
