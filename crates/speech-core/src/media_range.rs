//! Read-only audio response spans. A full GET is never silently truncated.
//! HTTP Range semantics: RFC 9110 sections 14.2 and 15.5.17.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Span { pub start:u64, pub length:u64, pub partial:bool }

fn decimal(value:&str)->Option<u64> {
    if value.is_empty()||!value.bytes().all(|b|b.is_ascii_digit()) {return None;}
    // Large valid numerals must not wrap. A huge suffix/end is clipped to the file;
    // a huge starting position is unsatisfiable.
    Some(value.bytes().fold(0u64,|n,b|n.saturating_mul(10).saturating_add(u64::from(b-b'0'))))
}
/// None means an invalid/unsatisfiable byte range; unsupported units/multipart
/// requests are deliberately ignored and receive the complete representation.
pub fn select(method:&str,range:Option<&str>,length:u64)->Option<Span> {
    if length==0 {return None;}
    let full=Span{start:0,length,partial:false};
    if method!="GET" {return Some(full);}
    let Some(raw)=range else {return Some(full);};
    let Some(value)=raw.strip_prefix("bytes=") else {return Some(full);};
    if value.contains(',') {return Some(full);}
    let (left,right)=value.split_once('-')?;
    let (start,end)=if left.is_empty() {
        let suffix=decimal(right)?;
        if suffix==0 {return None;}
        (length.saturating_sub(suffix),length-1)
    } else {
        let start=decimal(left)?;
        if start>=length {return None;}
        let end=if right.is_empty(){length-1}else{decimal(right)?.min(length-1)};
        if end<start {return None;}
        (start,end)
    };
    Some(Span{start,length:end-start+1,partial:true})
}

#[cfg(test)] mod tests {
    use super::*;
    #[test] fn full_get_larger_than_two_mib_is_complete(){assert_eq!(select("GET",None,4_000_000),Some(Span{start:0,length:4_000_000,partial:false}));}
    #[test] fn head_ignores_range(){assert_eq!(select("HEAD",Some("bytes=5-9"),100),Some(Span{start:0,length:100,partial:false}));}
    #[test] fn bounded_range(){assert_eq!(select("GET",Some("bytes=3-9"),100),Some(Span{start:3,length:7,partial:true}));}
    #[test] fn open_ended_range(){assert_eq!(select("GET",Some("bytes=95-"),100),Some(Span{start:95,length:5,partial:true}));}
    #[test] fn suffix_range(){assert_eq!(select("GET",Some("bytes=-12"),100),Some(Span{start:88,length:12,partial:true}));}
    #[test] fn large_suffix_is_complete_partial(){assert_eq!(select("GET",Some("bytes=-999999999999999999999999"),100),Some(Span{start:0,length:100,partial:true}));}
    #[test] fn oversized_end_is_clipped(){assert_eq!(select("GET",Some("bytes=90-999999999999999999999999"),100),Some(Span{start:90,length:10,partial:true}));}
    #[test] fn invalid_and_unsatisfiable_ranges(){for raw in ["bytes=100-","bytes=99999999999999999999999-","bytes=9-3","bytes=-0","bytes=-","bytes=x-2","bytes=1--2","bytes=+1-3"]{assert_eq!(select("GET",Some(raw),100),None,"{raw}");}}
    #[test] fn unsupported_units_and_multiple_ranges_are_ignored(){for raw in ["items=2-3","bytes=0-1,4-5"]{assert_eq!(select("GET",Some(raw),100),Some(Span{start:0,length:100,partial:false}));}}
    #[test] fn empty_representation_is_unsatisfiable(){assert_eq!(select("GET",Some("bytes=0-"),0),None);}
}
