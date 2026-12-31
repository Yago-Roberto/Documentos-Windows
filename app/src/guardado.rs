// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Yago Roberto Reis Costa
//! O que o programa guarda no computador: recentes, preferências e a assinatura. Também garante que só exista uma janela.

pub mod aparencia;
pub mod icones;

use std::fs::File;
use std::path::{Path, PathBuf};

use nucleo::Erro;
use nucleo::gravar::substituir;

/// Quantos arquivos ficam na lista de recentes.
const MAXIMO: usize = 200;

/// `%APPDATA%\Documentos` para o que fica e `%LOCALAPPDATA%\Documentos` para o que é só deste computador.
#[derive(Debug, Clone)]
pub struct Pastas {
    pub dados: PathBuf,
    pub local: PathBuf,
}

impl Pastas {
    pub fn do_sistema() -> Pastas {
        if let Some(p) = std::env::var_os("DOCUMENTOS_DADOS") {
            return Pastas::em(Path::new(&p));
        }
        let var = |n: &str| std::env::var_os(n).map(PathBuf::from).filter(|p| p.is_absolute());
        let casa = var("HOME").unwrap_or_else(std::env::temp_dir);
        Pastas {
            dados: var("APPDATA").unwrap_or_else(|| casa.join(".config")).join("Documentos"),
            local: var("LOCALAPPDATA").unwrap_or_else(|| casa.join(".cache")).join("Documentos"),
        }
    }

    pub fn em(p: &Path) -> Pastas {
        Pastas { dados: p.join("dados"), local: p.join("local") }
    }

    fn gravar(&self, nome: &str, conteudo: &[u8]) -> Result<(), Erro> {
        std::fs::create_dir_all(&self.dados)?;
        substituir(&self.dados.join(nome), |p| Ok(std::fs::write(p, conteudo)?))
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Recente {
    pub caminho: PathBuf,
    /// Segundos desde 1970.
    pub quando: i64,
    /// Página em que a leitura parou, a partir do zero.
    pub pagina: usize,
}

/// Lê os recentes, do mais novo para o mais antigo. Uma linha estragada é ignorada.
pub fn ler_recentes(p: &Pastas) -> Vec<Recente> {
    let t = std::fs::read(p.dados.join("recentes.txt")).unwrap_or_default();
    let mut l: Vec<Recente> = String::from_utf8_lossy(&t)
        .lines()
        .filter_map(|l| {
            let mut x = l.splitn(3, '\t');
            let (quando, pagina, caminho) = (x.next()?.parse().ok()?, x.next()?.parse().ok()?, x.next()?);
            (!caminho.is_empty()).then(|| Recente { caminho: caminho.into(), quando, pagina })
        })
        .collect();
    l.sort_by_key(|r| std::cmp::Reverse(r.quando));
    l
}

pub fn gravar_recentes(p: &Pastas, l: &[Recente]) -> Result<(), Erro> {
    let t: String = l
        .iter()
        .filter_map(|r| Some((r, r.caminho.to_str().filter(|c| !c.contains(['\n', '\r']))?)))
        .map(|(r, c)| format!("{}\t{}\t{c}\n", r.quando, r.pagina))
        .collect();
    p.gravar("recentes.txt", t.as_bytes())
}

/// Põe o arquivo no começo da lista, sem repetir.
pub fn lembrar(l: &mut Vec<Recente>, r: Recente) {
    l.retain(|x| x.caminho != r.caminho);
    l.insert(0, r);
    l.truncate(MAXIMO);
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Preferencias {
    pub noturno: bool,
    pub duas: bool,
    /// O painel ao lado das páginas: "n" nenhum, "m" miniaturas, "s" sumário.
    pub painel: char,
    pub largura: i32,
    pub altura: i32,
    pub maximizada: bool,
    pub tema: Escolha,
    /// Nada, enquanto ninguém escolheu: vale o padrão do computador.
    pub mica: Option<bool>,
    /// A cor de destaque é a do Windows, e não a do ícone.
    pub destaque: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Escolha {
    Windows,
    Claro,
    Escuro,
}

impl Default for Preferencias {
    fn default() -> Self {
        Preferencias { noturno: false, duas: false, painel: 'm', largura: 1280, altura: 800, maximizada: false, tema: Escolha::Windows, mica: None, destaque: true }
    }
}

pub fn ler_preferencias(p: &Pastas) -> Preferencias {
    let t = std::fs::read_to_string(p.dados.join("preferencias.txt")).unwrap_or_default();
    let mut r = Preferencias::default();
    for (c, v) in t.lines().filter_map(|l| l.split_once('=')) {
        let numero = |antes: i32| v.parse::<i32>().ok().filter(|n| (400..20000).contains(n)).unwrap_or(antes);
        match c {
            "noturno" => r.noturno = v == "sim",
            "duas" => r.duas = v == "sim",
            "painel" => r.painel = v.chars().next().filter(|c| "nms".contains(*c)).unwrap_or('m'),
            "largura" => r.largura = numero(r.largura),
            "altura" => r.altura = numero(r.altura),
            "maximizada" => r.maximizada = v == "sim",
            "tema" => {
                r.tema = match v {
                    "claro" => Escolha::Claro,
                    "escuro" => Escolha::Escuro,
                    _ => Escolha::Windows,
                }
            }
            "mica" => r.mica = ["nao", "sim"].iter().position(|x| *x == v).map(|i| i == 1),
            "destaque" => r.destaque = v != "framboesa",
            _ => {}
        }
    }
    r
}

pub fn gravar_preferencias(p: &Pastas, r: &Preferencias) -> Result<(), Erro> {
    let s = |b: bool| if b { "sim" } else { "nao" };
    let tema = match r.tema {
        Escolha::Windows => "windows",
        Escolha::Claro => "claro",
        Escolha::Escuro => "escuro",
    };
    let mica = r.mica.map_or(String::new(), |m| format!("mica={}\n", s(m)));
    let t = format!(
        "noturno={}\nduas={}\npainel={}\nlargura={}\naltura={}\nmaximizada={}\ntema={tema}\n{mica}destaque={}\n",
        s(r.noturno),
        s(r.duas),
        r.painel,
        r.largura,
        r.altura,
        s(r.maximizada),
        if r.destaque { "windows" } else { "framboesa" }
    );
    p.gravar("preferencias.txt", t.as_bytes())
}

pub fn ler_assinatura(p: &Pastas) -> Option<Vec<u8>> {
    std::fs::read(p.dados.join("assinatura.png")).ok()
}

pub fn gravar_assinatura(p: &Pastas, png: &[u8]) -> Result<(), Erro> {
    p.gravar("assinatura.png", png)
}

pub fn esquecer_assinatura(p: &Pastas) {
    let _ = std::fs::remove_file(p.dados.join("assinatura.png"));
}

/// A posse da única janela. Enquanto existir, os outros programas abertos entregam os arquivos a este.
pub struct Janela {
    _trava: File,
    pedidos: PathBuf,
}

impl Janela {
    /// Nada se já existe uma janela aberta.
    pub fn unica(p: &Pastas) -> std::io::Result<Option<Janela>> {
        std::fs::create_dir_all(&p.local)?;
        let trava = File::options().create(true).truncate(false).write(true).open(p.local.join("janela.trava"))?;
        match trava.try_lock() {
            Ok(()) => {}
            Err(std::fs::TryLockError::WouldBlock) => return Ok(None),
            Err(std::fs::TryLockError::Error(e)) => return Err(e),
        }
        let j = Janela { _trava: trava, pedidos: p.local.join("pedidos") };
        // Pedidos que sobraram de quando o programa não terminou direito
        j.receber();
        Ok(Some(j))
    }

    /// Os arquivos que outro programa pediu para abrir, ou nada se ninguém pediu. A lista vazia só traz a janela para a frente.
    pub fn receber(&self) -> Option<Vec<PathBuf>> {
        let mut nomes: Vec<PathBuf> =
            std::fs::read_dir(&self.pedidos).ok()?.flatten().map(|f| f.path()).filter(|f| f.extension().is_some_and(|e| e == "txt")).collect();
        nomes.sort();
        if nomes.is_empty() {
            return None;
        }
        let mut r = Vec::new();
        for n in nomes {
            let t = std::fs::read_to_string(&n).unwrap_or_default();
            let _ = std::fs::remove_file(&n);
            r.extend(t.lines().filter(|l| !l.is_empty()).map(PathBuf::from));
        }
        Some(r)
    }
}

/// Entrega os arquivos à janela que já está aberta.
pub fn entregar(p: &Pastas, arquivos: &[PathBuf]) -> Result<(), Erro> {
    let pasta = p.local.join("pedidos");
    std::fs::create_dir_all(&pasta)?;
    let t: String = arquivos.iter().filter_map(|a| a.to_str()).map(|a| format!("{a}\n")).collect();
    let agora = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
    let nome = pasta.join(format!("{agora}-{}", std::process::id()));
    // Só ganha o nome final depois de completo, para a outra janela não ler pela metade
    std::fs::write(nome.with_extension("novo"), t)?;
    Ok(std::fs::rename(nome.with_extension("novo"), nome.with_extension("txt"))?)
}

#[cfg(test)]
mod testes {
    use super::*;

    fn pastas(n: &str) -> Pastas {
        let p = std::env::temp_dir().join(format!("Guardado ção {n} {}", std::process::id()));
        let _ = std::fs::remove_dir_all(&p);
        Pastas::em(&p)
    }

    #[test]
    fn recentes_vao_e_voltam_e_linha_estragada_nao_atrapalha() {
        let p = pastas("recentes");
        assert!(ler_recentes(&p).is_empty());
        let r = |c: &str, q| Recente { caminho: c.into(), quando: q, pagina: 3 };
        let mut l = vec![r("C:/Ação.pdf", 5)];
        lembrar(&mut l, r("b.pdf", 9));
        lembrar(&mut l, r("C:/Ação.pdf", 10));
        assert_eq!(l.len(), 2);
        gravar_recentes(&p, &l).unwrap();
        assert_eq!(ler_recentes(&p), l);
        let f = p.dados.join("recentes.txt");
        let mut b = std::fs::read(&f).unwrap();
        b.splice(0..0, b"lixo\n\xff\xfe\t\t\nx\ty\tz\n".iter().copied());
        std::fs::write(&f, b).unwrap();
        assert_eq!(ler_recentes(&p), l);
    }

    #[test]
    fn preferencias_absurdas_viram_as_de_sempre() {
        let p = pastas("preferencias");
        let r = Preferencias { noturno: true, painel: 's', largura: 900, ..Default::default() };
        gravar_preferencias(&p, &r).unwrap();
        assert_eq!(ler_preferencias(&p), r);
        for (tema, mica) in [(Escolha::Claro, Some(true)), (Escolha::Escuro, Some(false)), (Escolha::Windows, None)] {
            let r = Preferencias { tema, mica, destaque: mica.is_none(), ..Default::default() };
            gravar_preferencias(&p, &r).unwrap();
            assert_eq!(ler_preferencias(&p), r);
        }
        std::fs::write(p.dados.join("preferencias.txt"), "largura=-5\npainel=\naltura=x\ntema=azul\nmica=talvez\ndestaque=\n").unwrap();
        assert_eq!(ler_preferencias(&p), Preferencias::default());
    }

    #[test]
    fn preferencias_da_versao_anterior_continuam_valendo() {
        let p = pastas("anterior");
        std::fs::create_dir_all(&p.dados).unwrap();
        std::fs::write(p.dados.join("preferencias.txt"), "noturno=sim\nduas=sim\npainel=s\nlargura=1000\naltura=700\nmaximizada=nao\n").unwrap();
        let r = Preferencias { noturno: true, duas: true, painel: 's', largura: 1000, altura: 700, ..Default::default() };
        assert_eq!(ler_preferencias(&p), r);
        assert_eq!((r.tema, r.mica, r.destaque), (Escolha::Windows, None, true));
    }

    #[test]
    fn segundo_programa_entrega_os_arquivos_ao_primeiro() {
        let p = pastas("unica");
        let j = Janela::unica(&p).unwrap().unwrap();
        assert!(Janela::unica(&p).unwrap().is_none());
        assert_eq!(j.receber(), None);
        entregar(&p, &["C:/Obra ção/a.pdf".into(), "b.pdf".into()]).unwrap();
        assert_eq!(j.receber(), Some(vec!["C:/Obra ção/a.pdf".into(), "b.pdf".into()]));
        entregar(&p, &[]).unwrap();
        assert_eq!(j.receber(), Some(vec![]));
        assert_eq!(j.receber(), None);
        drop(j);
        assert!(Janela::unica(&p).unwrap().is_some());
    }
}
