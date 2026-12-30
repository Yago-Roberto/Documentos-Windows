// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Yago Roberto Reis Costa
//! Renomeia em lote: calcula os nomes novos, para a pessoa ver antes, e depois faz e desfaz as mudanças no disco.

use std::cmp::Ordering;
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};

use chrono::{NaiveDate, TimeZone};
use fancy_regex::Regex;

use crate::arquivo::reservado;
use crate::arquivo::nome;
use crate::conv::{Achar, Partes, re};
use crate::gravar::explicar;
use crate::metadados::em_ms;
use crate::{Erro, aviso};

/// Um arquivo da lista e o que se sabe dele. [data] é a de criação, em milissegundos.
#[derive(Debug, Clone, Default)]
pub struct ParaRenomear {
    pub nome: String,
    pub data: Option<i64>,
    pub titulo: Option<String>,
    pub autor: Option<String>,
}

impl ParaRenomear {
    pub fn novo(nome: &str) -> Self {
        ParaRenomear { nome: nome.into(), ..Default::default() }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Letras {
    #[default]
    Iguais,
    Minusculas,
    Maiusculas,
    Iniciais,
}

/// Subpasta em que cada arquivo entra.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Separar {
    #[default]
    Nao,
    Ano,
    Mes,
    Tipo,
    Autor,
}

impl Separar {
    fn campo(self) -> Option<&'static str> {
        match self {
            Separar::Nao => None,
            Separar::Ano => Some("{ano}"),
            Separar::Mes => Some("{ano}-{mes}"),
            Separar::Tipo => Some("{tipo}"),
            Separar::Autor => Some("{autor}"),
        }
    }
}

#[derive(Debug, Clone)]
pub struct Regras {
    pub procurar: String,
    pub trocar: String,
    pub regex: bool,
    /// Diferencia maiúsculas de minúsculas ao procurar.
    pub maiusculas: bool,
    pub antes: String,
    pub novo: String,
    pub depois: String,
    pub inicio: usize,
    pub casas: usize,
    pub por_data: bool,
    pub letras: Letras,
    pub separar: Separar,
}

impl Default for Regras {
    fn default() -> Self {
        Regras {
            procurar: String::new(),
            trocar: String::new(),
            regex: false,
            maiusculas: false,
            antes: String::new(),
            novo: String::new(),
            depois: String::new(),
            inicio: 1,
            casas: 2,
            por_data: false,
            letras: Letras::Iguais,
            separar: Separar::Nao,
        }
    }
}

impl Regras {
    fn escreve(&self, campo: &str) -> bool {
        [&self.trocar, &self.antes, &self.novo, &self.depois].iter().any(|t| t.contains(campo))
            || self.separar.campo().is_some_and(|t| t.contains(campo))
    }

    pub fn numera(&self) -> bool {
        self.escreve("{n}")
    }

    /// Se é preciso abrir os arquivos para saber a data, o título ou o autor.
    pub fn ler_dentro(&self) -> bool {
        self.numera() && self.por_data
            || ["{data}", "{ano}", "{mes}", "{dia}", "{hora}", "{titulo}", "{autor}"].iter().any(|c| self.escreve(c))
    }
}

/// O que vai acontecer com um arquivo. [pasta] é a subpasta para onde ele vai. Com [problema], ele fica como está.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Proposta {
    pub nome: String,
    pub pasta: Option<String>,
    pub problema: Option<String>,
}

impl Proposta {
    /// Nome em minúsculas, com a subpasta, para comparar como o Windows compara.
    fn chave(&self) -> String {
        match &self.pasta {
            Some(p) => format!("{p}/{}", self.nome).to_lowercase(),
            None => self.nome.to_lowercase(),
        }
    }
}

/// Uma mudança no disco: troca o nome do arquivo de número [i] da lista ou o leva para uma subpasta.
#[derive(Debug, Clone, PartialEq)]
pub enum Passo {
    Nomear { i: usize, nome: String },
    Mover { i: usize, pasta: String },
}

/// Os campos que podem ser escritos no nome e o que o botão de cada um mostra.
pub const CAMPOS: [(&str, &str); 10] = [
    ("{n}", "Número"),
    ("{data}", "Data"),
    ("{ano}", "Ano"),
    ("{mes}", "Mês"),
    ("{dia}", "Dia"),
    ("{hora}", "Hora"),
    ("{titulo}", "Título"),
    ("{autor}", "Autor"),
    ("{tipo}", "Tipo"),
    ("{nome}", "Nome atual"),
];

/// O Windows aceita 255 letras em cada nome; a folga evita estourar o caminho inteiro.
const MAX_BYTES: usize = 240;

/// Nada se a expressão e o texto novo servem; senão, o motivo, para mostrar embaixo do campo.
pub fn erro_regex(r: &Regras) -> Option<String> {
    if !r.regex || r.procurar.is_empty() {
        return None;
    }
    let Ok(e) = Regex::new(&r.procurar) else { return Some("Expressão incompleta ou inválida".into()) };
    let grupos = e.captures_len() - 1;
    let pedidos = re!(r"(?<!\\)\$([0-9])").captures_iter(&r.trocar).filter_map(Result::ok).filter_map(|m| m.get(1)?.as_str().parse::<usize>().ok());
    match pedidos.max() {
        Some(n) if n > grupos => Some(match grupos {
            0 => "A expressão não tem grupos entre parênteses".into(),
            1 => "A expressão só tem 1 grupo".into(),
            _ => format!("A expressão só tem {grupos} grupos"),
        }),
        _ => None,
    }
}

/// Ordem em que os números são dados: "2" vem antes de "10".
pub fn ordenar(itens: &[ParaRenomear], por_data: bool) -> Vec<usize> {
    let mut r: Vec<usize> = (0..itens.len()).collect();
    let data = |i: usize| if por_data { itens[i].data.unwrap_or(i64::MAX) } else { 0 };
    r.sort_by(|a, b| data(*a).cmp(&data(*b)).then_with(|| natural(&itens[*a].nome, &itens[*b].nome)));
    r
}

fn natural(a: &str, b: &str) -> Ordering {
    let partes = |s: &str| -> Vec<String> {
        re!("[0-9]+|[^0-9]+").find_iter(&s.to_lowercase()).filter_map(Result::ok).map(|m| m.as_str().to_owned()).collect()
    };
    let (p, q) = (partes(a), partes(b));
    for (x, y) in p.iter().zip(&q) {
        let digito = |s: &str| s.starts_with(|c: char| c.is_ascii_digit());
        let c = if digito(x) && digito(y) {
            let (m, n) = (x.trim_start_matches('0'), y.trim_start_matches('0'));
            m.len().cmp(&n.len()).then_with(|| m.cmp(n))
        } else {
            x.cmp(y)
        };
        if c != Ordering::Equal {
            return c;
        }
    }
    p.len().cmp(&q.len()).then_with(|| a.cmp(b))
}

/// O nome novo de cada arquivo, na ordem da lista. [ocupados] são os nomes que já existem e não estão nela, em minúsculas:
/// "nome.pdf" na mesma pasta e "pasta/nome.pdf" nas subpastas.
pub fn propor<Z: TimeZone>(itens: &[ParaRenomear], r: &Regras, ocupados: &HashSet<String>, fuso: &Z) -> Vec<Proposta> {
    let expressao = if r.procurar.is_empty() || erro_regex(r).is_some() {
        None
    } else {
        let e = if r.regex { r.procurar.clone() } else { fancy_regex::escape(&r.procurar).into_owned() };
        Regex::new(&if r.maiusculas { e } else { format!("(?i){e}") }).ok()
    };
    let mut numero = vec![0; itens.len()];
    for (k, i) in ordenar(itens, r.por_data).into_iter().enumerate() {
        numero[i] = r.inicio + k;
    }
    let mut l: Vec<Proposta> = itens
        .iter()
        .zip(numero)
        .map(|(a, n)| {
            um(a, n, r, expressao.as_ref(), fuso)
                .unwrap_or_else(|p| Proposta { nome: a.nome.clone(), pasta: None, problema: Some(p) })
        })
        .collect();
    recusar_repetidos(itens, &mut l, ocupados);
    l
}

/// Escreve no texto [t] os grupos achados, como o Android: `$1` é o grupo 1 mesmo com uma letra logo depois, e a barra
/// invertida faz o sinal seguinte valer por ele mesmo.
fn com_grupos(t: &str, m: &Partes) -> String {
    let mut r = String::new();
    let mut it = t.chars().peekable();
    while let Some(c) = it.next() {
        match c {
            '\\' => r.extend(it.next()),
            '$' => {
                let mut n = None;
                while let Some(d) = it.peek().and_then(|d| d.to_digit(10)) {
                    let novo = n.unwrap_or(0) * 10 + d as usize;
                    if n.is_some() && novo >= m.len() {
                        break;
                    }
                    n = Some(novo);
                    it.next();
                }
                match n {
                    Some(n) => r.push_str(m.get(n).map_or("", |x| x.as_str())),
                    None => r.push('$'),
                }
            }
            _ => r.push(c),
        }
    }
    r
}

fn um<Z: TimeZone>(a: &ParaRenomear, n: usize, r: &Regras, expressao: Option<&Regex>, fuso: &Z) -> Result<Proposta, String> {
    let ponto = a.nome.rfind('.').filter(|p| *p > 0).unwrap_or(a.nome.len());
    let (base, ext) = a.nome.split_at(ponto);
    let campos = |modelo: &str, base: &str, proteger: bool| -> Result<String, String> {
        let mut erro = None;
        let t = re!(r"\{(n|data|ano|mes|dia|hora|titulo|autor|tipo|nome)\}").troca(modelo, |m| match dado(&m[1], a, n, r.casas, base, ext, fuso) {
            Ok(v) if proteger => v.replace('\\', "\\\\").replace('$', "\\$"),
            Ok(v) => v,
            Err(e) => {
                erro = Some(e);
                String::new()
            }
        });
        erro.map_or(Ok(t), |e| Err(format!("Este arquivo não tem {e}")))
    };
    let mut base = base.to_owned();
    if let Some(e) = expressao {
        // O que veio dos campos entra como texto, sem valer como parte da expressão
        let t = campos(&r.trocar, &base, r.regex)?;
        base = e.troca(&base, |m| if r.regex { com_grupos(&t, m) } else { t.clone() });
    }
    let meio = if r.novo.trim().is_empty() { base.clone() } else { campos(&r.novo, &base, false)? };
    let novo = campos(&r.antes, &base, false)? + &meio + &campos(&r.depois, &base, false)?;
    let novo = match r.letras {
        Letras::Iguais => novo,
        Letras::Minusculas => novo.to_lowercase(),
        Letras::Maiusculas => novo.to_uppercase(),
        Letras::Iniciais => re!(r"(?<![\p{L}\p{N}'’])\p{L}").troca(&novo.to_lowercase(), |m| m[0].to_uppercase()),
    };
    let novo = curto(limpo(&novo), MAX_BYTES.saturating_sub(ext.len()));
    let pasta = r.separar.campo().map(|c| campos(c, &base, false)).transpose()?.map(|p| curto(limpo(&p), MAX_BYTES));
    if novo.is_empty() || pasta.as_deref() == Some("") {
        return Err("O nome ficaria vazio".into());
    }
    let aceito = |s: String| if reservado(&s) { format!("_{s}") } else { s };
    Ok(Proposta { nome: aceito(novo + ext), pasta: pasta.map(aceito), problema: None })
}

/// O valor de um campo, ou o que falta no arquivo.
fn dado<Z: TimeZone>(campo: &str, a: &ParaRenomear, n: usize, casas: usize, base: &str, ext: &str, fuso: &Z) -> Result<String, &'static str> {
    let data = |f: &str| {
        let t = a.data.and_then(|d| fuso.timestamp_millis_opt(d).single()).ok_or("data")?;
        Ok(t.naive_local().format(f).to_string())
    };
    let texto = |t: &Option<String>, nome| t.as_deref().map(str::trim).filter(|t| !t.is_empty()).map(str::to_owned).ok_or(nome);
    match campo {
        "n" => Ok(format!("{n:0>casas$}")),
        "data" => data("%Y-%m-%d"),
        "ano" => data("%Y"),
        "mes" => data("%m"),
        "dia" => data("%d"),
        "hora" => data("%H-%M"),
        "titulo" => texto(&a.titulo, "título"),
        "autor" => texto(&a.autor, "autor"),
        "tipo" if ext.len() > 1 => Ok(ext[1..].to_uppercase()),
        "tipo" => Ok("Sem tipo".into()),
        _ => Ok(base.to_owned()),
    }
}

/// Tira o que o Windows não aceita num nome. Barra e dois-pontos viram hífen, porque quase sempre separam duas coisas.
fn limpo(s: &str) -> String {
    let s = re!(r"\s*[/\\:|]\s*").troca(s, |_| "-".into());
    let s: String = s.chars().filter(|c| !"*?\"<>".contains(*c) && !c.is_control()).collect();
    re!(" {2,}").troca(&s, |_| " ".into()).trim().trim_end_matches(['.', ' ']).to_owned()
}

fn curto(mut s: String, bytes: usize) -> String {
    while s.len() > bytes {
        s.pop();
    }
    s.truncate(s.trim_end().len());
    s
}

/// Marca quem ficaria com o nome de outro. Quem é recusado fica onde está, e o nome dele volta a estar ocupado.
fn recusar_repetidos(itens: &[ParaRenomear], l: &mut [Proposta], ocupados: &HashSet<String>) {
    let mut fixos = ocupados.clone();
    fixos.extend(l.iter().zip(itens).filter(|(p, _)| p.problema.is_some()).map(|(_, a)| a.nome.to_lowercase()));
    loop {
        let mut quantos: HashMap<String, usize> = HashMap::new();
        for p in l.iter().filter(|p| p.problema.is_none()) {
            *quantos.entry(p.chave()).or_default() += 1;
        }
        // Quem não muda de nome tem direito a ele; os outros é que esperam
        let ruins: Vec<usize> = (0..l.len())
            .filter(|&i| {
                let p = &l[i];
                let parado = p.pasta.is_none() && p.nome == itens[i].nome;
                p.problema.is_none() && !parado && (fixos.contains(&p.chave()) || quantos[&p.chave()] > 1)
            })
            .collect();
        if ruins.is_empty() {
            return;
        }
        let ja_existe: Vec<bool> = ruins.iter().map(|i| fixos.contains(&l[*i].chave())).collect();
        for (i, ja) in ruins.into_iter().zip(ja_existe) {
            let motivo = if ja { "Já existe um arquivo com este nome" } else { "Mais de um arquivo ficaria com este nome" };
            l[i].problema = Some(motivo.into());
            fixos.insert(itens[i].nome.to_lowercase());
        }
    }
}

/// Os nomes da pasta enquanto as mudanças são planejadas.
struct Pasta {
    cheios: HashMap<String, usize>,
    atual: Vec<String>,
    passos: Vec<Passo>,
}

impl Pasta {
    fn tem(&self, n: &str) -> bool {
        self.cheios.contains_key(&n.to_lowercase())
    }

    fn por(&mut self, n: &str) {
        *self.cheios.entry(n.to_lowercase()).or_default() += 1;
    }

    fn tirar(&mut self, n: &str) {
        let k = n.to_lowercase();
        if let Some(q) = self.cheios.get_mut(&k) {
            *q -= 1;
            if *q == 0 {
                self.cheios.remove(&k);
            }
        }
    }

    fn nomear(&mut self, i: usize, nome: String) {
        self.tirar(&self.atual[i].clone());
        self.por(&nome);
        self.atual[i] = nome.clone();
        self.passos.push(Passo::Nomear { i, nome });
    }

    /// Dá ao arquivo um nome que ninguém usa, só para liberar o que ele tem agora.
    fn provisorio(&mut self, i: usize, nome: &str) {
        let livre = (0..).map(|k| format!("~{i}-{k} {nome}")).find(|n| !self.tem(n));
        self.nomear(i, livre.unwrap_or_default());
    }
}

/// A ordem das mudanças. Um nome só é dado quando já está livre; numa troca em roda, como A por B e B por A, um deles passa
/// por um nome provisório.
pub fn passos(nomes: &[String], propostas: &[Proposta], ocupados: &HashSet<String>) -> Vec<Passo> {
    let mut d = Pasta { cheios: HashMap::new(), atual: nomes.to_vec(), passos: Vec::new() };
    ocupados.iter().filter(|n| !n.contains('/')).chain(nomes).for_each(|n| d.por(n));
    let muda = |i: &usize| propostas[*i].problema.is_none() && (propostas[*i].pasta.is_some() || propostas[*i].nome != nomes[*i]);
    let mut falta: VecDeque<usize> = (0..propostas.len()).filter(muda).collect();
    while let Some(&primeiro) = falta.front() {
        let mut andou = false;
        for _ in 0..falta.len() {
            let Some(i) = falta.pop_front() else { break };
            let p = &propostas[i];
            let livre = !d.tem(&p.nome);
            if let Some(pasta) = &p.pasta {
                // Dentro da subpasta o nome está livre, mas aqui ainda pode ser de outro
                let muda = p.nome != d.atual[i];
                if muda && livre {
                    d.nomear(i, p.nome.clone());
                } else if muda {
                    d.provisorio(i, &p.nome);
                }
                d.passos.push(Passo::Mover { i, pasta: pasta.clone() });
                d.tirar(&d.atual[i].clone());
                if muda && !livre {
                    d.passos.push(Passo::Nomear { i, nome: p.nome.clone() });
                }
            } else if p.nome.to_lowercase() == d.atual[i].to_lowercase() {
                // Só muda maiúscula por minúscula: para o Windows ainda é o mesmo nome
                d.provisorio(i, &p.nome);
                d.nomear(i, p.nome.clone());
            } else if livre {
                d.nomear(i, p.nome.clone());
            } else {
                falta.push_back(i);
                continue;
            }
            andou = true;
        }
        if !andou {
            d.provisorio(primeiro, &propostas[primeiro].nome);
        }
    }
    d.passos
}

/// Data que muitos programas põem no nome: "IMG_20240512_101500", "Captura 2024-05-12".
pub fn data_no_nome<Z: TimeZone>(nome: &str, fuso: &Z) -> Option<i64> {
    let m = re!(r"(?<![0-9])((?:19|20)[0-9]{2})[-_.]?(0[1-9]|1[0-2])[-_.]?(0[1-9]|[12][0-9]|3[01])(?:[-_ T.]{1,3}([01][0-9]|2[0-3])[-_.:h]?([0-5][0-9])[-_.:m]?([0-5][0-9])?(?![0-9]))?")
        .grupos(nome)?;
    let n = |i: usize| m.get(i).and_then(|x| x.as_str().parse::<u32>().ok()).unwrap_or(0);
    em_ms(NaiveDate::from_ymd_opt(n(1) as i32, n(2), n(3))?.and_hms_opt(n(4), n(5), n(6))?, fuso)
}

/// Os nomes que já existem na [pasta] e não estão entre os [arquivos], do jeito que [`propor`] espera.
pub fn ocupados(pasta: &Path, arquivos: &[PathBuf]) -> HashSet<String> {
    let nossos: HashSet<String> = arquivos.iter().map(|p| nome(p).to_lowercase()).collect();
    let ler = |p: &Path| std::fs::read_dir(p).into_iter().flatten().flatten().map(|e| e.path()).collect::<Vec<_>>();
    let mut r = HashSet::new();
    for p in ler(pasta) {
        let n = nome(&p).to_lowercase();
        if p.is_dir() {
            r.extend(ler(&p).iter().map(|x| format!("{n}/{}", nome(x).to_lowercase())));
        }
        if !nossos.contains(&n) {
            r.insert(n);
        }
    }
    r
}

/// O que [`aplicar`] fez, para mostrar e para desfazer.
#[derive(Debug, Default)]
pub struct Renomeados {
    /// Onde cada arquivo da lista está agora.
    pub agora: Vec<PathBuf>,
    /// O número do arquivo e por que ele não mudou.
    pub falhas: Vec<(usize, String)>,
    mudancas: Vec<(PathBuf, PathBuf)>,
    pastas: Vec<PathBuf>,
}

/// Troca o nome sem nunca passar por cima de outro arquivo.
fn mover(de: &Path, para: &Path) -> Result<(), Erro> {
    if std::fs::symlink_metadata(para).is_ok() {
        return aviso("Já existe um arquivo com este nome.");
    }
    std::fs::rename(de, para).map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound => Erro::Aviso("O arquivo não está mais na pasta.".into()),
        _ => Erro::Aviso(explicar(e).to_string().replace(" ou use Salvar como", "").replace(" Use Salvar como.", "")),
    })
}

/// Faz no disco o que a prévia mostrou. Um arquivo que falha volta ao nome antigo e não para os outros.
pub fn aplicar(arquivos: &[PathBuf], propostas: &[Proposta], ocupados: &HashSet<String>, andar: &mut dyn FnMut(usize, usize)) -> Renomeados {
    let nomes: Vec<String> = arquivos.iter().map(|p| nome(p)).collect();
    let mut r = Renomeados { agora: arquivos.to_vec(), ..Default::default() };
    let l = passos(&nomes, propostas, ocupados);
    for (k, passo) in l.iter().enumerate() {
        andar(k, l.len());
        let (Passo::Nomear { i, .. } | Passo::Mover { i, .. }) = passo;
        let i = *i;
        if r.falhas.iter().any(|f| f.0 == i) {
            continue;
        }
        let de = r.agora[i].clone();
        let para = match passo {
            Passo::Nomear { nome, .. } => de.with_file_name(nome),
            Passo::Mover { pasta, .. } => {
                let p = de.with_file_name(pasta);
                if std::fs::create_dir(&p).is_ok() {
                    r.pastas.push(p.clone());
                }
                p.join(nome(&de))
            }
        };
        match mover(&de, &para) {
            Ok(()) => {
                r.mudancas.push((de, para.clone()));
                r.agora[i] = para;
            }
            Err(e) => {
                r.falhas.push((i, e.to_string()));
                // Pode ter ficado com um nome provisório
                if de != arquivos[i] && mover(&de, &arquivos[i]).is_ok() {
                    r.mudancas.push((de, arquivos[i].clone()));
                    r.agora[i] = arquivos[i].clone();
                }
            }
        }
    }
    r
}

/// Volta os nomes antigos, de trás para a frente, e apaga as subpastas criadas que ficaram vazias. Devolve quantos não voltaram.
pub fn desfazer(r: &Renomeados) -> usize {
    let falhas = r.mudancas.iter().rev().filter(|(de, para)| mover(para, de).is_err()).count();
    for p in r.pastas.iter().rev() {
        // Só apaga pasta vazia
        let _ = std::fs::remove_dir(p);
    }
    falhas
}
