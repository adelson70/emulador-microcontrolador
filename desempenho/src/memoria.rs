//! Memória residente do processo, sem biblioteca externa.

/// Bytes residentes (working set no Windows, `VmRSS` no Linux). `None` em outras plataformas.
pub fn residente() -> Option<u64> {
    imp::residente()
}

#[cfg(windows)]
mod imp {
    /// `PROCESS_MEMORY_COUNTERS` do Windows.
    #[repr(C)]
    struct Contadores {
        cb: u32,
        falhas_de_pagina: u32,
        pico_working_set: usize,
        working_set: usize,
        pico_pool_paginado: usize,
        pool_paginado: usize,
        pico_pool_nao_paginado: usize,
        pool_nao_paginado: usize,
        pagefile: usize,
        pico_pagefile: usize,
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn GetCurrentProcess() -> isize;
        fn K32GetProcessMemoryInfo(processo: isize, c: *mut Contadores, cb: u32) -> i32;
    }

    pub fn residente() -> Option<u64> {
        let mut c = Contadores {
            cb: std::mem::size_of::<Contadores>() as u32,
            falhas_de_pagina: 0,
            pico_working_set: 0,
            working_set: 0,
            pico_pool_paginado: 0,
            pool_paginado: 0,
            pico_pool_nao_paginado: 0,
            pool_nao_paginado: 0,
            pagefile: 0,
            pico_pagefile: 0,
        };
        // SAFETY: `c` é uma struct local com o layout de PROCESS_MEMORY_COUNTERS e `cb` correto;
        // o pseudo-handle de GetCurrentProcess não precisa ser fechado.
        let ok = unsafe { K32GetProcessMemoryInfo(GetCurrentProcess(), &mut c, c.cb) };
        (ok != 0).then_some(c.working_set as u64)
    }
}

#[cfg(target_os = "linux")]
mod imp {
    pub fn residente() -> Option<u64> {
        let texto = std::fs::read_to_string("/proc/self/status").ok()?;
        let linha = texto.lines().find(|l| l.starts_with("VmRSS:"))?;
        let kb: u64 = linha.split_whitespace().nth(1)?.parse().ok()?;
        Some(kb * 1024)
    }
}

#[cfg(not(any(windows, target_os = "linux")))]
mod imp {
    pub fn residente() -> Option<u64> {
        None
    }
}

#[cfg(test)]
mod testes {
    #[test]
    fn mede_algo_plausivel() {
        if let Some(b) = super::residente() {
            assert!(b > 100_000, "{b}");
        }
    }
}
