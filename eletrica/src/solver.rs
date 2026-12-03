//! Sistema linear da análise nodal: montagem (estampas) e eliminação de Gauss.

/// Condutância mínima de cada nó ao terra: evita matriz singular em nó solto (resultado 0 V).
pub(crate) const GMIN: f64 = 1e-12;

/// Como um nó aparece no sistema: tensão conhecida ou a incógnita de número `k`.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Ref {
    Fixo(f64),
    Inc(usize),
}

#[derive(Default)]
pub(crate) struct Sistema {
    pub refs: Vec<Ref>,
    pub m: usize,
    mat: Vec<f64>,
    rhs: Vec<f64>,
}

impl Sistema {
    pub fn zerar(&mut self) {
        let m = self.m;
        self.mat.clear();
        self.mat.resize(m * m, 0.0);
        self.rhs.clear();
        self.rhs.resize(m, 0.0);
        for k in 0..m {
            self.mat[k * m + k] = GMIN;
        }
    }

    /// Condutância `g` entre dois nós.
    pub fn cond(&mut self, a: usize, b: usize, g: f64) {
        let m = self.m;
        match (self.refs[a], self.refs[b]) {
            (Ref::Inc(i), Ref::Inc(j)) if i != j => {
                self.mat[i * m + i] += g;
                self.mat[j * m + j] += g;
                self.mat[i * m + j] -= g;
                self.mat[j * m + i] -= g;
            }
            (Ref::Inc(i), Ref::Fixo(v)) | (Ref::Fixo(v), Ref::Inc(i)) => {
                self.mat[i * m + i] += g;
                self.rhs[i] += g * v;
            }
            _ => {}
        }
    }

    /// Condutância `g` entre o nó e uma fonte ideal de `v` volts (equivalente de Norton).
    pub fn cond_fixo(&mut self, n: usize, v: f64, g: f64) {
        if let Ref::Inc(i) = self.refs[n] {
            self.mat[i * self.m + i] += g;
            self.rhs[i] += g * v;
        }
    }

    /// Corrente `i` injetada no nó.
    pub fn injetar(&mut self, n: usize, i: f64) {
        if let Ref::Inc(k) = self.refs[n] {
            self.rhs[k] += i;
        }
    }

    /// Queda `vf` em série com condutância `g` de `a` para `b` (diodo conduzindo).
    pub fn serie(&mut self, a: usize, b: usize, vf: f64, g: f64) {
        self.cond(a, b, g);
        self.injetar(a, g * vf);
        self.injetar(b, -g * vf);
    }

    /// Tensão do nó depois de `resolver`.
    pub fn tensao(&self, n: usize) -> f64 {
        match self.refs[n] {
            Ref::Fixo(v) => v,
            Ref::Inc(k) => self.rhs[k],
        }
    }

    /// Gauss com pivô parcial; o vetor `rhs` vira a solução.
    pub fn resolver(&mut self) {
        let m = self.m;
        let (a, b) = (&mut self.mat, &mut self.rhs);
        for col in 0..m {
            let mut p = col;
            let mut maior = a[col * m + col].abs();
            for l in col + 1..m {
                let v = a[l * m + col].abs();
                if v > maior {
                    maior = v;
                    p = l;
                }
            }
            if maior < 1e-300 {
                continue;
            }
            if p != col {
                for c in 0..m {
                    a.swap(col * m + c, p * m + c);
                }
                b.swap(col, p);
            }
            let pivo = a[col * m + col];
            for l in col + 1..m {
                let f = a[l * m + col] / pivo;
                if f == 0.0 {
                    continue;
                }
                for c in col..m {
                    a[l * m + c] -= f * a[col * m + c];
                }
                b[l] -= f * b[col];
            }
        }
        for col in (0..m).rev() {
            let mut s = b[col];
            for c in col + 1..m {
                s -= a[col * m + c] * b[c];
            }
            let d = a[col * m + col];
            b[col] = if d.abs() < 1e-300 { 0.0 } else { s / d };
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn gauss_resolve_sistema_2x2() {
        // 2x + y = 5 ; x + 3y = 10  ->  x = 1, y = 3
        let mut s = Sistema {
            refs: vec![Ref::Inc(0), Ref::Inc(1)],
            m: 2,
            ..Default::default()
        };
        s.mat = vec![2.0, 1.0, 1.0, 3.0];
        s.rhs = vec![5.0, 10.0];
        s.resolver();
        assert!((s.rhs[0] - 1.0).abs() < 1e-12);
        assert!((s.rhs[1] - 3.0).abs() < 1e-12);
    }

    #[test]
    fn gauss_usa_pivo_quando_diagonal_e_zero() {
        // y = 2 ; x + y = 5
        let mut s = Sistema {
            refs: vec![Ref::Inc(0), Ref::Inc(1)],
            m: 2,
            ..Default::default()
        };
        s.mat = vec![0.0, 1.0, 1.0, 1.0];
        s.rhs = vec![2.0, 5.0];
        s.resolver();
        assert!((s.rhs[0] - 3.0).abs() < 1e-12);
        assert!((s.rhs[1] - 2.0).abs() < 1e-12);
    }
}
