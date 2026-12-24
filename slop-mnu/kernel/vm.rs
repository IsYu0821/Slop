//! Architecture-neutral virtual-memory area ledger. Hardware PTE work stays in arch.
pub const PAGE_SIZE:usize=4096; pub const MAX_AREAS:usize=2048;
// Anonymous mappings live in PML4 slot 130. The region is alone in its
// page table slot: two regions that share a slot also share the lower
// level indices, so a mapping in one of them would overwrite the page
// table entry of the other.
pub const MMAP_BASE:usize=0x0000_4100_0000_0000;
#[derive(Clone,Copy,Debug,Default,PartialEq,Eq)]
pub struct ResourceStats{pub areas:usize,pub bytes:usize,pub pages:usize}
#[derive(Clone,Copy,Default,PartialEq,Eq)] pub struct VmFlags(pub u8);
impl VmFlags { pub const READ:Self=Self(1);pub const WRITE:Self=Self(2);pub const EXEC:Self=Self(4);pub const USER:Self=Self(8);pub const ANON:Self=Self(16);pub const EXTERNAL:Self=Self(32);pub const SHARED:Self=Self(64);pub const DEVICE:Self=Self(128);pub fn contains(self,x:Self)->bool{self.0&x.0==x.0} }
#[derive(Clone,Copy)] pub enum VmKind { Anon, File { ino: u64, offset: u64 }, Stack, Brk, Device }
/* Two file mappings are the same when they refer to the same inode and offset. */
impl PartialEq for VmKind{fn eq(&self,other:&Self)->bool{match (self,other){(VmKind::Anon,VmKind::Anon)=>true,(VmKind::File{ino:ai,offset:ao},VmKind::File{ino:bi,offset:bo})=>ai==bi&&ao==bo,(VmKind::Stack,VmKind::Stack)=>true,(VmKind::Brk,VmKind::Brk)=>true,(VmKind::Device,VmKind::Device)=>true,_=>false}}}
impl Default for VmKind { fn default()->Self { VmKind::Anon } }
#[derive(Clone,Copy,Default,PartialEq)] pub struct Area{pub start:usize,pub end:usize,pub flags:VmFlags,pub kind:VmKind,pub cow:bool,pub locked:bool,pub lin_vma:u64}
fn right_piece(a:Area,start:usize)->Area{let mut r=Area{start,..a};if let VmKind::File{ino,offset}=a.kind{r.kind=VmKind::File{ino,offset:offset.saturating_add((start-a.start)as u64)};}r}
pub struct Map{areas:[Area;MAX_AREAS],len:usize,next_hint:usize}
impl Clone for Map{
 fn clone(&self)->Self{
  let out=Map{areas:self.areas,len:self.len,next_hint:self.next_hint};
  for a in &self.areas[..self.len]{if let VmKind::File{ino,..}=a.kind{if crate::vfs::memfd_is_tracked(ino){crate::vfs::memfd_ref_get(ino);}}}
  out
 }
}
impl Drop for Map{
 fn drop(&mut self){
  for i in 0..self.len{if let VmKind::File{ino,..}=self.areas[i].kind{if crate::vfs::memfd_is_tracked(ino){crate::vfs::memfd_ref_put(ino);}}}
  self.len=0;
 }
}
impl Map{
 pub const fn new()->Self{Self{areas:[Area{start:0,end:0,flags:VmFlags(0),kind:VmKind::Anon,cow:false,locked:false,lin_vma:0};MAX_AREAS],len:0,next_hint:MMAP_BASE}}
  pub fn insert(&mut self,start:usize,len:usize,flags:VmFlags,kind:VmKind,cow:bool)->Result<(),i64>{
  if start%PAGE_SIZE!=0||len==0{return Err(crate::errno::EINVAL)} let end=start.checked_add(align_up(len)?).ok_or(crate::errno::ENOMEM)?;
  if start<crate::usercopy::USER_MIN||end>crate::usercopy::USER_MAX{return Err(crate::errno::ENOMEM)}
  /* Merge with a contiguous neighbor of the same kind/flags/cow instead
     of burning a slot per growth step (the brk path inserts one piece per
     call, which otherwise exhausts the ledger).
     File mappings are never merged: two adjacent mmaps of the same file
     range (e.g. two SHM views of offset 0) share kind/flags but cover
     different virtual ranges over the same file range. Merging them
     corrupts file-offset math on faults (the second view would resolve
     to file offsets past the end). */
  let mergeable=match kind{VmKind::File{..}|VmKind::Device=>false,_=>true};
  for i in 0..self.len{
   let a=&self.areas[i];
   let merge_prev=mergeable&&a.end==start&&a.kind==kind&&a.flags==flags&&a.cow==cow;
   let merge_next=mergeable&&a.start==end&&a.kind==kind&&a.flags==flags&&a.cow==cow;
   if merge_prev{self.areas[i].end=end;
    /* Absorb a following contiguous area when it matches. */
    if i+1<self.len&&self.areas[i+1].start==end&&self.areas[i+1].kind==kind&&self.areas[i+1].flags==flags&&self.areas[i+1].cow==cow{
     self.areas[i].end=self.areas[i+1].end;
     for j in i+1..self.len-1{self.areas[j]=self.areas[j+1];}
     self.len-=1;}
    return Ok(())}
   if merge_next{self.areas[i].start=start;
    /* Absorb a preceding contiguous area when it matches. */
    if i>0&&self.areas[i-1].end==start&&self.areas[i-1].kind==kind&&self.areas[i-1].flags==flags&&self.areas[i-1].cow==cow{
     self.areas[i-1].end=self.areas[i].end;
     for j in i..self.len-1{self.areas[j]=self.areas[j+1];}
     self.len-=1;}
    return Ok(())}
  }
  if self.len==MAX_AREAS{crate::println!("diag vmax-hit pid={}",crate::task::current_pid());return Err(crate::errno::ENOMEM)}
  if self.areas[..self.len].iter().any(|a|start<a.end&&a.start<end){return Err(crate::errno::EEXIST)}
  let mut at=self.len;for i in 0..self.len{if start<self.areas[i].start{at=i;break}}
  for i in (at..self.len).rev(){self.areas[i+1]=self.areas[i]} self.areas[at]=Area{start,end,flags,kind,cow,locked:false,lin_vma:0};self.len+=1;
  if let VmKind::File{ino,..}=kind{if crate::vfs::memfd_is_tracked(ino){crate::vfs::memfd_ref_get(ino);}}
  Ok(())
 }
  pub fn allocate_below(&mut self,len:usize,limit:usize,flags:VmFlags,kind:VmKind,cow:bool)->Result<usize,i64>{
   let size=align_up(len)?;
   let mut p=align_up(0x1000_0000)?;
   while p.checked_add(size).map(|e|e<=limit).unwrap_or(false) {
    let mut collision=None;
    for a in &self.areas[..self.len] { if p<a.end&&a.start<p+size { collision=Some(a.end); break; } }
    match collision { Some(n)=>{p=align_up(n)?;}, None=>{self.insert(p,size,flags,kind,cow)?; return Ok(p);} }
   }
   Err(crate::errno::ENOMEM)
  }
  pub fn allocate(&mut self,len:usize,flags:VmFlags,kind:VmKind,cow:bool)->Result<usize,i64>{let size=align_up(len)?;let mut p=self.next_hint;loop{let candidate_end=p.checked_add(size).ok_or(crate::errno::ENOMEM)?;let mut collision=None;for a in &self.areas[..self.len]{if p<a.end&&a.start<candidate_end{collision=Some(a.end);break}}match collision{Some(n)=>{p=align_up(n)?;if p.checked_add(size).filter(|e|*e<=crate::usercopy::USER_MAX).is_none(){return Err(crate::errno::ENOMEM)}},None=>break}}self.insert(p,size,flags,kind,cow)?;self.next_hint=p+size;Ok(p)}
  /* Non-MAP_FIXED mmap address hint: Linux returns the hinted address when
     that range is free (CUDA uses this while reserving its VA space). */
  pub fn allocate_hint(&mut self,hint:usize,len:usize,flags:VmFlags,kind:VmKind,cow:bool)->Result<usize,i64>{
   let size=align_up(len)?;
   if hint!=0 && hint%PAGE_SIZE==0 {
    if let Some(end)=hint.checked_add(size) {
     if hint>=crate::usercopy::USER_MIN && end<=crate::usercopy::USER_MAX
      && !self.areas[..self.len].iter().any(|a|hint<a.end&&a.start<end)
     {
      self.insert(hint,size,flags,kind,cow)?;
      return Ok(hint);
     }
    }
   }
   self.allocate(len,flags,kind,cow)
  }
 /* MAP_FIXED replaces whatever was mapped there: the overlapping parts of
    the old areas are dropped and the new area takes their place. */
 pub fn replace(&mut self,start:usize,len:usize,flags:VmFlags,kind:VmKind,cow:bool)->Result<(),i64>{
  if start%PAGE_SIZE!=0||len==0{return Err(crate::errno::EINVAL)}
  let end=start.checked_add(align_up(len)?).ok_or(crate::errno::ENOMEM)?;
  let mut out=[Area::default();MAX_AREAS];let mut n=0usize;
  for i in 0..self.len{
   let a=self.areas[i];
   if a.end<=start||a.start>=end{if n==MAX_AREAS{return Err(crate::errno::ENOMEM)}out[n]=a;n+=1;continue}
   if a.start<start{out[n]=Area{end:start,..a};n+=1}
   if a.end>end{out[n]=right_piece(a,end);n+=1}
  }
  for i in 0..self.len{
   let a=self.areas[i];
   if a.end<=start||a.start>=end{continue}
   if let VmKind::File{ino,..}=a.kind{if crate::vfs::memfd_is_tracked(ino){
    let left=a.start<start;let right=a.end>end;
    if left{crate::vfs::memfd_ref_get(ino);}if right{crate::vfs::memfd_ref_get(ino);}
    crate::vfs::memfd_ref_put(ino);
   }}
  }
  self.areas=out;self.len=n;
  self.insert(start,len,flags,kind,cow)
 }
 pub fn remove(&mut self,start:usize,len:usize)->Result<(),i64>{
  if start%PAGE_SIZE!=0{return Err(crate::errno::EINVAL)}
  let end=start.checked_add(align_up(len)?).ok_or(crate::errno::EINVAL)?;
  let mut out=[Area::default();MAX_AREAS];
  let mut n=0usize;
  for i in 0..self.len{
   let a=self.areas[i];
   if a.end<=start||a.start>=end{if n==MAX_AREAS{return Err(crate::errno::ENOMEM)}out[n]=a;n+=1;continue}
   if a.start<start{out[n]=Area{end:start,..a};n+=1}
   if a.end>end{out[n]=right_piece(a,end);n+=1}
  }
  for i in 0..self.len{
   let a=self.areas[i];
   if a.end<=start||a.start>=end{continue}
   if let VmKind::File{ino,..}=a.kind{if crate::vfs::memfd_is_tracked(ino){
    let pieces=(a.start<start) as u32+(a.end>end) as u32;
    if pieces==2{crate::vfs::memfd_ref_get(ino);}else if pieces==0{crate::vfs::memfd_ref_put(ino);}
   }}
  }
  self.areas=out;self.len=n;Ok(())
 }
  pub fn protect(&mut self,start:usize,len:usize,flags:VmFlags)->Result<(),i64>{
  if start%PAGE_SIZE!=0{return Err(crate::errno::EINVAL)}
  let end=start.checked_add(align_up(len)?).ok_or(crate::errno::EINVAL)?;
  let mut cursor=start;
  for a in &self.areas[..self.len]{
   if a.end<=cursor{continue}
   if a.start>cursor{return Err(crate::errno::ENOMEM)}
   cursor=a.end;
   if cursor>=end{break}
  }
  if cursor<end{return Err(crate::errno::ENOMEM)}
  let mut out=[Area::default();MAX_AREAS];
  let mut n=0usize;
  for i in 0..self.len{
   let a=self.areas[i];
   if a.end<=start||a.start>=end{if n==MAX_AREAS{return Err(crate::errno::ENOMEM)}out[n]=a;n+=1;continue}
   if n+3>MAX_AREAS{return Err(crate::errno::ENOMEM)}
   if a.start<start{out[n]=Area{end:start,..a};n+=1}
   out[n]=Area{start:core::cmp::max(a.start,start),end:core::cmp::min(a.end,end),flags,..a};n+=1;
   if a.end>end{out[n]=right_piece(a,end);n+=1}
  }
  for i in 0..self.len{
   let a=self.areas[i];
   if a.end<=start||a.start>=end{continue}
   if let VmKind::File{ino,..}=a.kind{if crate::vfs::memfd_is_tracked(ino){
    if a.start<start{crate::vfs::memfd_ref_get(ino);}if a.end>end{crate::vfs::memfd_ref_get(ino);}
   }}
  }
  self.areas=out;self.len=n;Ok(())
 }
  pub fn validate(&self,ptr:usize,len:usize,write:bool)->bool{let end=match ptr.checked_add(len){Some(v)=>v,None=>return false};self.areas[..self.len].iter().any(|a|ptr>=a.start&&end<=a.end&&a.flags.contains(VmFlags::USER)&&(!write||a.flags.contains(VmFlags::WRITE)))}
  pub fn resource_stats(&self)->ResourceStats{
   let mut stats=ResourceStats{areas:self.len,bytes:0,pages:0};
   for area in &self.areas[..self.len]{let bytes=area.end-area.start;stats.bytes=stats.bytes.saturating_add(bytes);stats.pages=stats.pages.saturating_add(bytes/PAGE_SIZE);}
   stats
  }
  pub fn area(&self,index:usize)->Option<Area>{self.areas.get(index).filter(|_|index<self.len).copied()}
  pub fn flags_at(&self,address:usize)->Option<VmFlags>{self.areas[..self.len].iter().find(|a|address>=a.start&&address<a.end).map(|a|a.flags)}
  pub fn find_vma(&self,address:usize)->Option<Area>{self.areas[..self.len].iter().find(|a|address>=a.start&&address<a.end).copied()}
  pub fn find_vma_ceil(&self,address:usize)->Option<Area>{self.areas[..self.len].iter().find(|a|a.end>address).copied()}
  pub fn set_cow(&mut self,start:usize,end:usize,cow:bool)->Result<(),i64>{let a=self.areas[..self.len].iter_mut().find(|a|a.start==start&&a.end==end).ok_or(crate::errno::EINVAL)?;a.cow=cow;Ok(())}
  pub fn set_locked_range(&mut self,addr:usize,len:usize,locked:bool)->Result<(),i64>{let end=addr.checked_add(len).ok_or(crate::errno::EINVAL)?;for a in self.areas[..self.len].iter_mut(){if a.start>=addr && a.end<=end {a.locked=locked}}Ok(())}
  /* Ranges that must stay physically shared after fork: MAP_SHARED
     anonymous pages and kernel-backed mappings such as an io_uring ring. */
  pub fn shared_writable_ranges(&self,mut cb:impl FnMut(usize,usize)){for a in &self.areas[..self.len]{if a.flags.contains(VmFlags::WRITE)&&(a.flags.contains(VmFlags::SHARED)||a.flags.contains(VmFlags::EXTERNAL)){cb(a.start,a.end);}}}
  pub fn mark_all_cow(&mut self){for i in 0..self.len{if !self.areas[i].flags.contains(VmFlags::EXTERNAL){self.areas[i].cow=true;}}}
  pub fn clear(&mut self){
   for i in 0..self.len{if let VmKind::File{ino,..}=self.areas[i].kind{if crate::vfs::memfd_is_tracked(ino){crate::vfs::memfd_ref_put(ino);}}}
   self.areas=[Area{start:0,end:0,flags:VmFlags(0),kind:VmKind::Anon,cow:false,locked:false,lin_vma:0};MAX_AREAS];self.len=0;self.next_hint=MMAP_BASE;
  }
  pub fn dup_linux_vmas(&mut self)->Result<(),i64>{
   let mut any=false;
   for i in 0..self.len{if self.areas[i].lin_vma!=0{any=true;break;}}
   if !any{return Ok(());}
   let table=crate::kheap::kzalloc(MAX_AREAS*16);
   if table.is_null(){for i in 0..self.len{self.areas[i].lin_vma=0;}return Err(crate::errno::ENOMEM);}
   let mut count=0usize;
   for i in 0..self.len{
    let old=self.areas[i].lin_vma;
    if old==0{continue;}
    let mut dup=0u64;
    for j in 0..count{
     let p=table.wrapping_add(j*16);
     let prev=unsafe{core::ptr::read_unaligned(p as *const u64)};
     if prev==old{dup=unsafe{core::ptr::read_unaligned(p.add(8) as *const u64)};break;}
    }
    if dup==0{
     dup=unsafe{crate::linux_compat::linux_vma_dup(old)};
     if dup==0{
      for j in 0..count{
       let p=table.wrapping_add(j*16+8);
       let v=unsafe{core::ptr::read_unaligned(p as *const u64)};
       unsafe{crate::linux_compat::linux_vma_close(v);}
      }
      for k in 0..self.len{self.areas[k].lin_vma=0;}
      crate::kheap::kfree(table);
      return Err(crate::errno::ENOMEM);
     }
     unsafe{
      core::ptr::write_unaligned(table.add(count*16) as *mut u64,old);
      core::ptr::write_unaligned(table.add(count*16+8) as *mut u64,dup);
     }
     count+=1;
    }
    self.areas[i].lin_vma=dup;
   }
   crate::kheap::kfree(table);
   Ok(())
  }
  pub fn set_lin_vma(&mut self,addr:usize,vma:u64){for a in &mut self.areas[..self.len]{if addr>=a.start&&addr<a.end{a.lin_vma=vma;return;}}}
  pub fn take_lin_vma_overlaps(&mut self,start:usize,end:usize)->([u64;16],usize){let mut out=[0u64;16];let mut n=0usize;for a in &self.areas[..self.len]{if a.lin_vma!=0&&a.start<end&&a.end>start{if n<out.len(){out[n]=a.lin_vma;n+=1;}}}for a in &mut self.areas[..self.len]{if a.lin_vma!=0&&out[..n].contains(&a.lin_vma){a.lin_vma=0;}}(out,n)}
}
fn align_up(v:usize)->Result<usize,i64>{if v==0{return Err(crate::errno::EINVAL)}v.checked_add(PAGE_SIZE-1).map(|x|x&!(PAGE_SIZE-1)).ok_or(crate::errno::ENOMEM)}

pub fn resource_self_test()->bool{
 let mut map=Map::new();let flags=VmFlags(VmFlags::USER.0|VmFlags::READ.0|VmFlags::WRITE.0);
 let start=MMAP_BASE;
 if map.insert(start,PAGE_SIZE*3,flags,VmKind::Anon,false).is_err(){return false}
 let stats=map.resource_stats();
 if stats.areas!=1||stats.bytes!=PAGE_SIZE*3||stats.pages!=3{return false}
 if map.protect(start,PAGE_SIZE*3,VmFlags(VmFlags::USER.0|VmFlags::READ.0)).is_err(){return false}
 map.clear();
 map.resource_stats()==ResourceStats::default()
}
