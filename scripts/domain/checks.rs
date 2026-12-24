//! Independent regression properties over the production functions.
use super::{alignment::*, editing::*, motion::*, *};

verus! {
    fn chapter_boundary(a:i64,b:i64)
        requires 0<=a<b
    {
        let first=chapter_index(&[a,b],b-1);
        let second=chapter_index(&[a,b],b);
        assert(first==Some(0usize) && second==Some(1usize));
        let before=chapter_index(&[a,b],a-1);
        assert(before.is_none());
    }
    fn malformed_vod(t:i64) {
        use playlist::Event::*;
        let incomplete=playlist::vod(&[Duration(t),Address]);
        let unpaired=playlist::vod(&[Duration(t),End]);
        let after=playlist::vod(&[Duration(t),Address,End,Tag]);
        let complete=playlist::vod(&[Duration(t),Address,End]);
        proof { reveal_with_fuel(playlist::read,6); }
        assert(incomplete.is_none() && unpaired.is_none() && after.is_none());
        assert(complete.is_some()==(t>0));
        assert(t>0 ==> complete.unwrap().ns==t && complete.unwrap().segments==1);
    }
    fn invalid_inputs(s:&[u8],i:usize)
        requires i<s.len(),s[i as int]<=32 || s[i as int]>126
    {
        let value=boundary::credential(s);
        assert(value.is_none());
        let empty=boundary::credential(&[]);
        let path=[46u8,46,47,97];
        let traversal=boundary::component(&path);
        assert(!task_byte(path@,2));
        assert(empty.is_none() && !traversal);
    }
    fn max_id_and_ns() {
        let top=[57u8,50,50,51,51,55,50,48,51,54,56,53,52,55,55,53,56,48,55];
        let over=[57u8,50,50,51,51,55,50,48,51,54,56,53,52,55,55,53,56,48,56];
        proof {
            let d=seq![57u8,50,50,51,51,55,50,48,51,54,56,53,52,55,55,53,56,48];
            assert(top@ =~= d.push(55));
            assert(over@ =~= d.push(56));
            reveal_with_fuel(decimal_value,21);
            assert(decimal_value(top@,19)==9223372036854775807);
            assert(decimal_value(over@,19)==-1);
            assert(scaled(top@,19) =~= top@);
            assert(scaled(over@,19) =~= over@);
            assert forall |i:int| 0<=i<19 implies 48<= #[trigger] top@[i] <=57 by {}
        }
        let a=codec::positive(&top);
        let b=codec::positive(&over);
        let x=nanoseconds(&top,9,0);
        let y=nanoseconds(&over,9,0);
        assert(a==Some(i64::MAX) && a==x && b.is_none() && b==y);
    }
    fn repeated_utf8() {
        let wrapped=[229u8,147,136,229,147,136,10,229,147,136];
        let text=names::plain(&wrapped);
        let word=[229u8,147,136,229,147,136];
        let hits=names::word_hits(&text,&word);
        proof {
            reveal_with_fuel(names::flattened,12);
            assert(text@ =~= seq![229u8,147,136,229,147,136,229,147,136]);
            assert(names::matches_at(text@,word@,0) && names::matches_at(text@,word@,3));
            assert forall |p:int| #[trigger] names::matches_at(text@,word@,p) implies p==0 || p==3 by {
                assert(text@[p]==word@[0]);
            }
            let i=choose |i:int| 0<=i<hits.len() && hits@[i]==0;
            let j=choose |j:int| 0<=j<hits.len() && hits@[j]==3;
            assert(i<j);
            if hits.len()>2 {assert(hits@[0]<hits@[1]<hits@[2]);}
            assert(hits.len()==2);
        }
        let ambiguous=names::select_hit(&hits,None);
        let position=names::select_hit(&hits,Some(2)).unwrap();
        assert(ambiguous.is_none() && position==3 && position+word.len()==9);
        let span=names::locate(&text,&word,Some(2));
        let missing=names::locate(&text,&word,None);
        assert(span==Some((3usize,9usize)) && missing.is_none());
    }
    fn bad_digit(id:&[u8], member:i64, k:usize)
        requires k < id.len(), id[k as int]<48 || id[k as int]>57 || (k==0 && id[0]==48)
    {
        let accepted=plan_member(id,member);
        let parsed=codec::positive(id);
        assert(!accepted && parsed.is_none());
    }
    fn guests(host:i64, other:fields::Atom) {
        use fields::Atom::*;
        let solo=cast::participants(host,List(0),&[],&[]);
        let missing=cast::participants(host,Absent,&[],&[]);
        let who:&[fields::Atom]=&[other];
        let empty:&[fields::Atom]=&[];
        let one=cast::participants(host,List(1),who,who);
        let repeated=cast::participants(host,List(2),&[other,other],&[]);
        let next=cast::participants(host,List(0),empty,who);
        proof {
            let a=who@;
            let b=seq![other,other];
            assert(!cast::guest(b,host,1));
            assert(cast::guest(a,host,0)==(cast::member(other)>0 && cast::member(other)!=host));
            assert(cast::listed(a,1,cast::member(other)));
            assert(cast::allowed(a,host,other)==(cast::member(other)>0));
            assert(cast::allowed(empty@,host,other)==(cast::member(other)>0 && cast::member(other)==host));
            if cast::member(other)>0 && cast::member(other)!=host {
                assert forall |i:int| 0<=i<a.len() implies #[trigger] cast::guest(a,host,i) by {assert(i==0);}
                assert forall |i:int| 0<=i<a.len() implies #[trigger] cast::allowed(a,host,a[i]) by {assert(i==0);}
            }
        }
        assert(solo.is_some()==(host>0) && missing.is_none() && repeated.is_none());
        assert(one.is_some()==(host>0 && cast::member(other)>0 && cast::member(other)!=host));
        assert(one.is_some() ==> next.is_none());
    }
    fn onset_boundary(s:&[(i64,usize,usize)], i:usize, after:i64)
        requires i<s.len(),s[i as int].0>i64::MIN,s[i as int].0<=after,
            forall |j:int,k:int| 0<=j<k<s.len() ==> (#[trigger] s[j]).0<(#[trigger] s[k]).0
    {
        let t=s[i].0;
        let before=phrase_cursor(s,t-1);
        let current=phrase_cursor(s,t);
        let later=phrase_cursor(s,after);
        proof {
            if before<i {assert(s[i-1].0>t-1);}
            if before>i {assert(s[before-1].0<=t-1);}
            if current<=i {assert(s[i as int].0>t);}
            if current>i+1 {assert(s[current-1].0<=t);}
            if later<=i {assert(s[i as int].0>after);}
        }
        assert(before==i && current==i+1 && later>=current);
        if i+1<s.len() && after<s[i+1].0 {
            if later>i+1 {assert(s[later-1].0<=after);}
            assert(later==current);
        }
    }
    fn pair_clock(a:i64,b:i64,lo:i64,hi:i64) {
        let valid = aligned(2,&[a,b],true,lo,hi);
        let missing = aligned(2,&[a],true,lo,hi);
        let bad_type = aligned(2,&[a,b],false,lo,hi);
        assert(valid == (0 <= lo <= a < b < hi));
        assert(!missing && !bad_type);
    }
    fn speech_buffer(n:usize, start:u64, scores:&[u64])
        requires 0<n<=288000,start+n<=u64::MAX,
            if n<288000 { scores.len()==0 } else {scores.len()==151}
    {
        let cut=speech_cut(n,scores).unwrap();
        let next=pcm_advance(start,cut,2*n).unwrap();
        assert(next.0>start && next.0+next.1/2==start+n);
        assert(n<288000 ==> cut==n && next.1==0);
        if n==288000 {
            let k=cut/800-205;
            assert(164000<=cut<=284000);
            if k>0 {assert(scores[k as int]<scores[0]);}
            assert((forall |i:int| 0<=i<151 ==> scores[0]<=#[trigger] scores[i]) ==> cut==164000);
        }
    }
    fn video_only(pair:bool,matched:bool,title:bool,cover:bool) {
        let action=replacement_cover(true,title,cover,pair,matched);
        assert(action!=CoverAction::Upload);
        assert((action==CoverAction::Reject)==(title || !cover || (!pair && !matched)));
    }
    fn payload_guard(pair:bool,restricted:bool,old:&[u8],cover:&[u8],sent:&[u8],image:&[u8]) {
        let action=replacement_cover(true,false,cover.len()>0,pair,restricted);
        let ok=payload_allowed(true,action,old,cover,sent,image);
        assert(ok == ((pair || restricted) && cover.len()>0 && old.len()>0
            && old@==sent@ && cover@==image@));
    }
    fn stale_fields(old:&[&[u8]],new:&[&[u8]],field:usize)
        requires field<old.len(),field<new.len(),old[field as int]@!=new[field as int]@
    {
        let current=boundary::review_fields(old,new);
        assert(!current);
    }
    fn public_evidence(e:boundary::Edition) {
        let legacy=boundary::episode_verified(None,e.viewer,false);
        let accepted=boundary::public_edition(e);
        assert(accepted ==> e.viewer==e.creator && e.viewer!=e.old && e.new==e.viewer
            && e.page_cid==Some(e.new) && (!e.collection || e.episode_cid==Some(e.new))
            && e.archive.tagged && e.archive.private==Some(0i64) && e.metadata);
        assert(!legacy);
    }
    fn no_transfer(keys:PlanKeys, member:i64, other:i64, live:&[u8], foreign:&[u8],
        revision:Option<i64>, expected:i64, changed:i64) {
        let saved = saved_plan(keys,member,live,revision,expected);
        let another = saved_plan(keys,other,foreign,revision,changed);
        assert(saved ==> member > 0 && keys.member.is_some() && keys.live.is_some()
            && live.len() > 0 && revision == Some(expected) && expected >= 0);
        assert(saved ==> (another == (other == member && foreign@ == live@ && changed == expected)));
        let missing = saved_plan(PlanKeys { member:None, ..keys },member,live,revision,expected);
        let absent = saved_plan(PlanKeys { live:None, ..keys },member,live,revision,expected);
        assert(!missing && !absent);
    }

    proof fn matrix_limit(n:int, m:int)
        requires n >= 0, m >= 0
        ensures enabled(n,m) == (n > 0 && m > 0 && n*m <= 65536)
    {
        if n > 0 && m > 0 {
            vstd::arithmetic::div_mod::lemma_fundamental_div_mod(65536,m);
            let q = 65536int/m;
            let r = 65536int%m;
            assert((n <= q) == (n*m <= 65536)) by(nonlinear_arith)
                requires m > 0, 65536 == m*q+r, 0 <= r < m;
            assert(n*m <= 65536 ==> n <= 65536 && m <= 65536) by(nonlinear_arith)
                requires n > 0, m > 0;
        }
    }

    fn submission_boundary(member:i64, live:i64, first:usize, pos:usize, total:usize,
        current:i64, requested:bool, keyword_match:bool, repair:bool, previous_attempt:bool,
        observed_member:i64, observed_live:i64)
    {
        let index = direct_index(DirectScope { member, live, first, inputs:total, topics:total },
            observed_member, observed_live, pos, total);
        let request = Submission { phase:Phase::Review, member, active:current, version:true,
            snapshot:true, account:true, sealed:true, epoch:1, approved:1, consumed:previous_attempt,
            receipt:false, direct:true, repair };
        let evidence = DirectEvidence { enabled:true, requested, epoch:1, owner:true, config:true,
            target:true, persisted:true, files:true, inputs:true, topics:keyword_match };
        let allowed = can_submit(request, Some(evidence));
        assert((index.is_some() && allowed) == (0 < first <= pos <= total &&
            0 < current == member == observed_member && 0 < live == observed_live &&
            requested && keyword_match && !repair && !previous_attempt));
    }

    fn receipt_boundary(phase:Phase, duplicate:bool, same_version:bool, same_owner:bool, pending:bool) {
        let result = can_record(phase, ReceiptEvidence { member:1, sealed_member:1,
            live:true, clip:true, sealed_version:true, current_version:same_version, duplicate,
            pending, owner:same_owner });
        assert(result == (phase == Phase::Submitting && !duplicate && same_version && same_owner && pending));
    }

    fn release_after_edit(current:bool, public:bool, superseded:bool) {
        let p = Publication { posted:true, pending:!public, public, visible:public, zone:true,
            declaration:true, collection:true, error:false };
        let node = release_node(p,ReleaseInput {discarded:false,has_post:true,rejected:superseded,
            decision:superseded,abandoned:false,replacement:superseded,current});
        let next = if node.0 { Some(1usize) } else { None };
        let released = release_chain(&[(node.1,next),(true,None)],0);
        proof { reveal_with_fuel(terminal,3); }
        assert(released == (current && (superseded || public)));
    }

    fn terminal_outcomes(skipped:bool, receipt:bool, verified:bool, rejected:bool) {
        let flags = ClipOutcome { skipped, receipt, verified, rejected };
        let phase = if skipped { Phase::Review } else { Phase::Posted };
        let normal = outcome(phase,1,3,false,flags);
        let repair = outcome(phase,1,3,true,flags);
        let step = finish_step(phase,1,3,false,receipt,verified,PriorPosts { published:0, rejected });
        let next = continue_run(1,3,Some(2),true,flags);
        let jump = continue_run(1,3,Some(3),true,flags);
        let busy = continue_run(1,3,Some(2),false,flags);
        assert(next == ((skipped && !receipt && !verified && !rejected) ||
            (!skipped && receipt && ((verified && !rejected) || (!verified && rejected)))));
        assert(!jump && !busy);
        assert(next == normal.is_some() && next == repair.is_some() && next == step.is_some());
        assert(next ==> normal.unwrap() == (2usize,verified) && repair.unwrap() == (0usize,verified));
        assert(next ==> step.unwrap().0 == 2 && step.unwrap().1 == (if verified { 1int } else { 0int }));
    }

    fn scope_change(owner:bool, epoch:bool, config:bool, target:bool, plan:bool, inputs:bool, output:bool) {
        let resumed = resume_scope(true,true,false,ScopeMatch { owner,epoch,config,target,plan,inputs });
        let direct = direct_allowed(true,true,Phase::Review,true,false,DirectMatch { owner,config,output });
        assert(resumed == (owner && epoch && config && target && plan && inputs));
        assert(direct == (owner && config && output));
    }

    fn receipt_chain(first:u64, second:u64, third:u64, uncertain:bool) {
        let links = [(first,second,uncertain),(second,third,true)];
        let valid = edit_path(&links,2);
        assert(links@[0].0 == first && links@[1].0 == second);
        assert(valid ==> valid_link(links@,0) && valid_link(links@,1));
        assert(valid_link(links@,0) == (first > 0 && second > 0 && first != second && !uncertain));
        assert(valid_link(links@,1) == (second > 0 && third > 0 && first != third && second != third));
        proof {
            if valid_link(links@,0) && valid_link(links@,1) {
                assert forall |i:int| 0 <= i < 2 implies #[trigger] valid_link(links@,i) by {
                    assert(i == 0 || i == 1);
                }
            }
        }
        assert(valid == (first > 0 && second > 0 && third > 0 && first != second &&
            first != third && second != third && !uncertain));
        let retry = edit_response(None,false,false);
        let audit = edit_response(None,false,true);
        assert(retry == EditResponse::Block && audit == EditResponse::Inspect);
        let stale = replacement_visible(first,second,second,first,false,None,true);
        let missing = replacement_visible(first,second,second,second,true,None,true);
        assert(!stale && !missing);
    }

    fn same_version(old:&[u8], new:&[u8], cid:u64, other:u64) {
        let fresh = replacement_input(cid,None,old,new,true);
        assert(fresh == (cid > 0 && old.len() == 64 && new.len() == 64 && old@ != new@));
        let first = replacement_input(cid,None,old,old,true);
        let repeated = replacement_input(cid,Some((cid,new)),old,new,true);
        let changed = replacement_input(cid,Some((other,old)),new,new,true);
        let normal = replacement_input(cid,Some((cid,new)),old,new,false);
        assert(!first && !repeated);
        assert(changed == (cid > 0 && cid == other && old.len() == 64 && new.len() == 64 && old@ != new@));
        assert(normal == (cid > 0));
    }

    fn task_names() {
        let ok = task_name(&[232u8,175,149,230,160,183,45,118,49,46,49]);
        let traversal = [46u8,46,47,111,117,116,115,105,100,101];
        let c1 = [97u8,194,133];
        let colon = [97u8,58,98];
        let separator = [97u8,92,98];
        let outside = task_name(&traversal);
        let control = task_name(&c1);
        let drive = task_name(&colon);
        let backslash = task_name(&separator);
        assert(!task_byte(traversal@,2) && !task_byte(c1@,2));
        assert(!task_byte(colon@,1) && !task_byte(separator@,1));
        assert(ok);
        assert(!outside && !control && !drive && !backslash);
    }

    fn decimal_precision() {
        let truncated = [49u8];
        let ns = nanoseconds(&truncated,0,-10);
        assert(!exact(truncated@,0,-10));
        assert(ns.is_none());
        let digits = [49u8,48,48];
        let one = nanoseconds(&digits,0,-11);
        assert(point(digits@,0,-11) == 1);
        assert(exact(digits@,0,-11));
        proof {
            reveal_with_fuel(decimal_value,2);
            assert(scaled(digits@,1)[0] == 49);
            assert(decimal_value(scaled(digits@,1),1) == 1);
        }
        assert(one == Some(1i64));
    }

    pub(super) proof fn decimal_prefix(x:Seq<u8>, y:Seq<u8>, n:nat)
        requires n <= x.len(), n <= y.len(), forall |i:int| 0 <= i < n ==> x[i] == y[i]
        ensures decimal_value(x,n) == decimal_value(y,n)
        decreases n
    {
        if n > 0 {
            decimal_prefix(x,y,(n-1) as nat);
            assert(x[n-1] == y[n-1]);
        }
    }

    // All exact three-place decimals in range, including times beyond 10 seconds.
    fn from_milliseconds(d:&[u8]) -> (ns:i64)
        requires 4 <= d.len() <= 128,
            0 <= decimal_value(d@,d.len() as nat) <= i64::MAX/1000000
        ensures ns == decimal_value(d@,d.len() as nat)*1000000
    {
        proof {
            let n = d@.len();
            let v = decimal_value(d@,n);
            let s = scaled(d@,point(d@,3,0));
            assert(s.len() == n+6);
            assert(exact(d@,3,0));
            decimal_prefix(d@,s,n);
            let k = n as int;
            assert(s[k] == 48 && s[k+1] == 48 && s[k+2] == 48 &&
                s[k+3] == 48 && s[k+4] == 48 && s[k+5] == 48);
            assert(decimal_value(s,n+1) == v*10);
            assert(decimal_value(s,n+2) == v*100);
            assert(decimal_value(s,n+3) == v*1000);
            assert(decimal_value(s,n+4) == v*10000);
            assert(decimal_value(s,n+5) == v*100000);
            assert(decimal_value(s,n+6) == v*1000000);
        }
        nanoseconds(d,3,0).unwrap()
    }

    fn cut_from_digits(left:&[u8], right:&[u8])
        requires 4 <= left.len() <= 128, 4 <= right.len() <= 128,
            0 <= decimal_value(left@,left.len() as nat) <= i64::MAX/1000000,
            0 <= decimal_value(right@,right.len() as nat) <= i64::MAX/1000000
    {
        let a = from_milliseconds(left);
        let b = from_milliseconds(right);
        let ok = valid(a,b,i64::MAX);
        let span = media_window(a,b);
        assert(ok == (decimal_value(right@,right.len() as nat) -
            decimal_value(left@,left.len() as nat) >= 50));
        assert(span.is_some() == ok);
        assert(ok ==> span.unwrap().0*1000 == a && span.unwrap().1*1000 == b-a);
    }

    fn exact_emphasis() {
        let line = [(0i64,2_000_000_000i64)];
        let full = Some((0i64,2_000_000_000i64));
        let short = Some((0i64,600_000_000i64));
        let beat = Some((500_000_000i64,3u8));
        let before = motion_at(&line,0,499_000_000,full,beat);
        let peak = motion_at(&line,0,680_000_000,full,beat);
        let falling = motion_at(&line,0,950_000_000,full,beat);
        let after = motion_at(&line,0,1_400_000_000,full,beat);
        let small = motion_at(&line,0,540_000_000,short,beat);
        let last = motion_at(&line,0,599_000_000,short,beat);
        let brief = motion_at(&line,0,0,Some((0,300_000_000)),beat);
        let start = motion_at(&line,0,0,full,beat);
        assert(before == STILL && brief == STILL);
        assert(peak.phase == 1000);
        assert(right(2_000_000_000,short) == 600_000_000);
        assert(beat_clock(40_000_000,100_000_000) == 180) by(compute);
        assert(beat_clock(99_000_000,100_000_000) == 180) by(compute);
        assert(small.phase == pulse(beat_clock(40_000_000,100_000_000)));
        assert(last.phase == pulse(beat_clock(99_000_000,100_000_000)));
        assert(small.phase == 1000);
        assert(last.phase == 1000);
        assert(500 < falling.phase < 1000 && after.phase==0);
        let wide = placement(peak,100,50,200,80);
        let narrow = placement(peak,100,50,111,80);
        let low = placement(peak,100,50,200,51);
        let missing = placement(peak,100,50,99,80);
        let huge = placement(peak,u32::MAX,u32::MAX,u32::MAX,u32::MAX);
        let settled = placement(after,100,50,200,80);
        let lifted = placement(start,100,50,200,52);
        assert(wide == Some((1300u32,0u32)) && narrow == Some((1110u32,0u32)));
        assert(low == Some((1020u32,0u32)) && missing.is_none());
        assert(huge == Some((1000u32,0u32)) && settled == Some((1000u32,0u32)));
        assert(lifted == Some((1000u32,2u32)));
        let joined = entrance(160_000_000,500_000_000,true,true);
        let separate = entrance(160_000_000,500_000_000,false,true);
        let flowing = entrance(500_000_000,120_000_000,true,false);
        assert(joined == (1000u32,0u32) && separate.0 < 1000 && flowing == joined);
    }

    fn sampled(duration:i64, ntsc:bool, i:usize) -> (at:i64)
        requires 399_000_000 <= duration <= 401_000_000, i < 12
        ensures 0 <= at < duration,
            at == (if ntsc { (2*i+1)*500500000000/30000 } else { (2*i+1)*500000000/30 })
    {
        if ntsc {
            if duration*30000 < 12012000000000 {
                assert(duration*30000/1001000000000==11 && duration*30000%1001000000000>500500000000);
            } else {
                assert(duration*30000/1001000000000==12 && duration*30000%1001000000000<500500000000);
            }
            assert(frame_total(duration as int,30000,1001) == Some(12usize));
            let count = frame_count(duration,Rate(30000,1001)).unwrap();
            assert(count == 12);
            frame_time(0,duration,i,count,30000,1001).unwrap()
        } else {
            if duration<400000000 {
                assert(duration*30/1000000000==11 && duration*30%1000000000>500000000);
            } else {
                assert(duration*30/1000000000==12 && duration*30%1000000000<500000000);
            }
            assert(frame_total(duration as int,30,1) == Some(12usize));
            let count = frame_count(duration,Rate(30,1)).unwrap();
            assert(count == 12);
            frame_time(0,duration,i,count,30,1).unwrap()
        }
    }

    fn cue_opacity(t:i64, duration:i64) -> (alpha:u32)
        requires 0 <= t < duration
        ensures alpha == solo_alpha(t as int,duration as int),
            duration < 400_000_000 ==> alpha == 1000,
            duration >= 400_000_000 && t < 80_000_000 ==> alpha < 1000
    {
        let spans = [(0i64,duration)];
        motion_at(&spans,0,t,None,None).alpha
    }

    // All frames at either rate, including both sides of the 400 ms boundary.
    fn cue_clock(duration:i64, ntsc:bool, i:usize, j:usize, k:usize)
        requires 399_000_000 <= duration <= 401_000_000, i <= j <= k < 12
    {
        let a = sampled(duration,ntsc,i);
        let b = sampled(duration,ntsc,j);
        let c = sampled(duration,ntsc,k);
        assert(0 <= a <= b <= c < duration);
        let x = cue_opacity(a,duration);
        let y = cue_opacity(b,duration);
        let z = cue_opacity(c,duration);
        assert(duration < 400_000_000 ==> x == 1000 && y == 1000 && z == 1000);
        assert(duration >= 400_000_000 && i == 0 ==> x < 1000);
        proof { no_second_peak(a as int,b as int,c as int,duration as int); }
        assert(y >= x || y >= z);
    }

    proof fn pin_gap(a:Seq<Option<i64>>, l:int, k:int, h:int, t:i64, start:i64, end:i64)
        requires filled(a,k,t), 0 <= l < k < h < a.len(), a[l] == Some(start), a[h] == Some(end),
            0 <= start < end,
            forall |p:int| l < p < h ==> a[p].is_none()
        ensures t == start + (k-l)*(end-start)/(h-l)
    {
        assert(a[k].is_none());
        let (i,j) = choose |i:int,j:int| #[trigger] between_anchors(a,i,k,j,t);
        if i < l { assert(a[l].is_none()); }
        if i > l { assert(a[i].is_none()); }
        if j > h { assert(a[h].is_none()); }
        if j < h { assert(a[j].is_none()); }
        assert(between_anchors(a,l,k,h,t));
    }

    // Equal text follows the diagonal of the LCS even when characters
    // repeat. Interior characters of one token must not acquire an onset.
    proof fn diagonal(x:Seq<char>,y:Seq<(i64,char)>,i:int,k:int,start:i64)
        requires x.len()==y.len(),0<=i<=k<x.len(),k>0,
            forall |j:int| 0<=j<x.len() ==> #[trigger] x[j]==y[j].1
        ensures seek(x,y,i,i,if i==0{start}else{y[i-1].0},k)==
            (if y[k].0>y[k-1].0{Some(y[k].0)}else{None})
        decreases k-i
    {
        assert(x[i]==y[i].1);
        if i<k {diagonal(x,y,i+1,k,start);}
    }

    proof fn split_clock(x:Seq<char>,y:Seq<(i64,char)>,p:int,a:i64,m:i64,b:i64)
        requires x.len()==y.len(),0<p<x.len(),enabled(x.len() as int,y.len() as int),
            forall |j:int| 0<=j<x.len() ==> #[trigger] x[j]==y[j].1,
            forall |j:int| 0<=j<p ==> #[trigger] y[j].0==y[0].0,
            forall |j:int| p<=j<y.len() ==> #[trigger] y[j].0==m,
            0<=a<=y[0].0<m<b
        ensures anchors(x,y,a,b)[0]==Some(a),anchors(x,y,a,b)[x.len() as int]==Some(b),
            anchors(x,y,a,b)[p]==Some(m),
            forall |k:int| 0<k<x.len() && k!=p ==> #[trigger] anchors(x,y,a,b)[k].is_none()
    {
        assert forall |k:int| 0<k<x.len() implies #[trigger] anchors(x,y,a,b)[k]==
            (if k==p {Some(m)} else {None}) by {
            diagonal(x,y,0,k,a);
            assert(y[k-1].0==(if k<=p{y[0].0}else{m}));
            assert(y[k].0==(if k<p{y[0].0}else{m}));
        }
    }
    spec fn left_word(row:json::Transcript)->Seq<char>{json::characters(json::words(row)[0])}
    spec fn right_word(row:json::Transcript)->Seq<char>{json::characters(json::words(row)[1])}
    // These hypotheses describe the two-token case of the general row
    // contract. No restriction on repeated characters or word widths.
    #[verifier::rlimit(24)]
    fn two_words(row:&json::Transcript,x:&[char],a:i64,m:i64,b:i64)
        ->(r:(Vec<i64>,Option<usize>))
        requires json::ready(*row),json::words(*row).len()==2,
            json::moment(tree::field(*row,"start"))==a,
            json::moment(tree::field(*row,"end"))==b,json::clock(*row)[1]==m,
            x@==left_word(*row)+right_word(*row),left_word(*row).len()>0,right_word(*row).len()>0,
            enabled(x.len() as int,x.len() as int)
        ensures ({
            let p=left_word(*row).len() as int;
            &&& r.1==Some(p as usize) && r.0.len()==x.len()+1
            &&& r.0@[0]==a && r.0@[p]==m && r.0@[x.len() as int]==b
            &&& forall |j:int| 0<j<p ==> #[trigger] r.0@[j]==a+j*(m-a)/p
            &&& forall |j:int| p<j<x.len() ==> #[trigger] r.0@[j]==m+(j-p)*(b-m)/(x.len()-p)
        })
    {
        let spoken=json::anchors(row).unwrap();
        proof {
            let l=left_word(*row);
            let h=right_word(*row);
            let t=json::clock(*row);
            let p=l.len() as int;
            reveal_with_fuel(json::speech,3);
            assert(t.len()==2 && a<=t[0]<t[1]<b);
            assert(spoken@==json::stamped(l,t[0])+json::stamped(h,t[1]));
            assert forall |j:int| 0<=j<x.len() implies #[trigger] x@[j]==spoken@[j].1 by {
                if j<p {assert(x@[j]==l[j]);} else {assert(x@[j]==h[j-p]);}
            }
            assert forall |j:int| 0<=j<p implies #[trigger] spoken@[j].0==spoken@[0].0 by {};
            assert forall |j:int| p<=j<spoken.len() implies #[trigger] spoken@[j].0==m by {};
            split_clock(x@,spoken@,p,a,m,b);
        }
        let (out,mark)=align(x,&spoken,a,b,Some(m));
        proof {
            let p=left_word(*row).len() as int;
            let s=anchors(x@,spoken@,a,b);
            assert(s[p]==Some(m));
            assert(exists |k:int| 0<k<x.len() && s[k]==Some(m));
            assert(mark.is_some() && s[mark.unwrap() as int]==Some(m));
            if mark.unwrap() as int!=p {assert(s[mark.unwrap() as int].is_none());}
            assert(mark==Some(p as usize));
            assert(filled(s,0,out@[0]) && filled(s,p,out@[p]) && filled(s,x.len() as int,out@[x.len() as int]));
            assert(out@[0]==a && out@[p]==m && out@[x.len() as int]==b);
            assert forall |j:int| 0<j<p implies #[trigger] out@[j]==a+j*(m-a)/p by {
                assert(filled(s,j,out@[j]));
                pin_gap(s,0,j,p,out@[j],a,m);
            }
            assert forall |j:int| p<j<x.len() implies #[trigger] out@[j]==m+(j-p)*(b-m)/(x.len()-p) by {
                assert(filled(s,j,out@[j]));
                pin_gap(s,p,j,x.len() as int,out@[j],m,b);
            }
        }
        (out,mark)
    }

    // Witness for the pipeline above. Both the whole clock and a single
    // entry may be null. Neither may be misread as an empty or shorter row.
    #[verifier::rlimit(30)]
    fn transcript_row(missing:bool,null_item:bool)->(ok:bool)
        ensures ok==(!missing && !null_item)
    {
        use tree::Node;
        let (l,left)=json::token_chars("现在");
        let (r,right)=json::token_chars("出发");
        let mut tokens=Vec::new();
        tokens.push(Node::Text(l));
        tokens.push(Node::Text(r));
        let mut times=Vec::new();
        times.push(Node::Num(&[49u8,46,49]));
        times.push(if null_item {Node::Null} else {Node::Num(&[49u8,46,53,53])});
        let mut object=Vec::new();
        object.push(("times",if missing {Node::Null} else {Node::Array(times)}));
        object.push(("tokens",Node::Array(tokens)));
        let start:&[u8]=&[49u8];
        let end:&[u8]=&[50u8];
        object.push(("start",Node::Num(start)));
        object.push(("end",Node::Num(end)));
        let row=Node::Object(object);
        proof {
            reveal_strlit("tokens");reveal_strlit("times");reveal_strlit("start");reveal_strlit("end");
            reveal_strlit("现在");reveal_strlit("出发");
            reveal_with_fuel(tree::find,6);
            assert(left && right);
            assert(json::words(row).len()==2);
            assert(left_word(row) =~= seq!['现','在']);
            assert(right_word(row) =~= seq!['出','发']);
        }
        if missing || null_item {
            let v=json::anchors(&row);
            proof {
                if !missing {assert(tree::at(tree::field(row,"times"),1) is Null);}
                assert(v.is_none());
            }
            return v.is_some();
        }
        let x=['现','在','出','发'];
        proof {
            codec::transcript_times();
            assert(start@ =~= seq![49u8]);
            assert(end@ =~= seq![50u8]);
            assert(json::moment(tree::field(row,"start"))==1000000000);
            assert(json::moment(tree::field(row,"end"))==2000000000);
            let t=json::clock(row);
            assert(t.len()==2 && t[0]==1100000000 && t[1]==1550000000);
            assert forall |i:int| 0<=i<t.len() implies 1000000000<=#[trigger] t[i]<2000000000 by {
                assert(i==0 || i==1);
            }
            assert(json::ordered(t,1000000000,2000000000));
            assert(json::text(json::words(row))) by {
                assert forall |k:int| 0<=k<2 implies (#[trigger] json::words(row)[k]) is Text by {
                    assert(k==0 || k==1);
                }
            }
            assert(json::ready(row));
            assert(x@ =~= left_word(row)+right_word(row));
        }
        let (steps,mark)=two_words(&row,&x,1000000000,1550000000,2000000000);
        assert(mark==Some(2usize) && steps@[1]==1275000000 && steps@[3]==1775000000);
        true
    }

    proof fn measured_slots(x:Seq<char>, y:Seq<(i64,char)>)
        requires x == seq!['甲','乙','丙','丁','戊','己','庚'],
            y == seq![(10i64,'甲'),(42i64,'丁'),(44i64,'戊')]
        ensures anchors(x,y,10,80) ==
            seq![Some(10i64),None,None,Some(42i64),Some(44i64),None,None,Some(80i64)]
    {
        assert(score(x,y,5,3) == 0 && score(x,y,3,3) == 0 &&
            score(x,y,2,3) == 0 && score(x,y,1,3) == 0);
        assert(score(x,y,4,2) == 1);
        assert(score(x,y,3,2) == 1);
        assert(score(x,y,2,2) == 1);
        assert(score(x,y,1,2) == 1);
        assert(score(x,y,3,1) == 2);
        assert(score(x,y,2,1) == 2);
        let expected = seq![Some(10i64),None,None,Some(42i64),Some(44i64),None,None,Some(80i64)];
        assert forall |k:int| 0 < k < 7 implies #[trigger] seek(x,y,0,0,10,k) == expected[k] by {
            if k >= 5 { assert(seek(x,y,5,3,44,k) == None); }
            if k >= 4 { assert(seek(x,y,4,2,42,k) == expected[k]); }
            if k >= 3 { assert(seek(x,y,3,1,10,k) == expected[k]); }
            if k >= 2 { assert(seek(x,y,2,1,10,k) == expected[k]); }
            assert(seek(x,y,1,1,10,k) == expected[k]);
        }
        assert(anchors(x,y,10,80) =~= expected);
    }

    fn interpolated_emphasis() {
        let x = ['甲','乙','丙','丁','戊','己','庚'];
        let y = [(10i64,'甲'),(42i64,'丁'),(44i64,'戊')];
        let (result,measured) = align(&x,&y,10,80,Some(42));
        let (again,inferred) = align(&x,&y,10,80,Some(56));
        let anchors = [Some(10i64),None,None,Some(42i64),Some(44i64),None,None,Some(80i64)];
        proof {
            assert(x@ =~= seq!['甲','乙','丙','丁','戊','己','庚']);
            assert(y@ =~= seq![(10i64,'甲'),(42i64,'丁'),(44i64,'戊')]);
            measured_slots(x@,y@);
            assert(anchors@ =~= super::alignment::anchors(x@,y@,10,80));
        }
        assert(measured == Some(3usize) && inferred.is_none());
        assert(filled(anchors@,0,result@[0]) && filled(anchors@,3,result@[3]) &&
            filled(anchors@,4,result@[4]) && filled(anchors@,7,result@[7]));
        assert(filled(anchors@,1,result@[1]) && filled(anchors@,2,result@[2]) &&
            filled(anchors@,5,result@[5]) && filled(anchors@,6,result@[6]));
        assert(result@[0] == 10 && result@[3] == 42 && result@[4] == 44 && result@[7] == 80);
        proof {
            pin_gap(anchors@,0,1,3,result@[1],10,42);
            pin_gap(anchors@,0,2,3,result@[2],10,42);
            pin_gap(anchors@,4,5,7,result@[5],44,80);
            pin_gap(anchors@,4,6,7,result@[6],44,80);
        }
        assert(result@[1] == 20 && result@[2] == 31 && result@[5] == 56 && result@[6] == 68);
        proof { same_times(anchors@,result@,again@); }
    }

    proof fn same_times(a:Seq<Option<i64>>, x:Seq<i64>, y:Seq<i64>)
        requires x.len() == a.len(), y.len() == a.len(),
            forall |k:int| 0 <= k < a.len() ==> #[trigger] filled(a,k,x[k]),
            forall |k:int| 0 <= k < a.len() ==> #[trigger] filled(a,k,y[k])
        ensures x == y
    {
        assert forall |k:int| 0 <= k < a.len() implies #[trigger] x[k] == y[k] by {
            assert(filled(a,k,x[k]) && filled(a,k,y[k]));
            if a[k].is_none() {
                let (l,h) = choose |l:int,h:int| #[trigger] between_anchors(a,l,k,h,x[k]);
                let (i,j) = choose |i:int,j:int| #[trigger] between_anchors(a,i,k,j,y[k]);
                if i < l { assert(a[l].is_none()); }
                if i > l { assert(a[i].is_none()); }
                if j > h { assert(a[h].is_none()); }
                if j < h { assert(a[j].is_none()); }
                assert(l == i && h == j);
            }
        }
        assert(x =~= y);
    }

    fn corrected_words() {
        let x = ['今','天','下','雨'];
        let y = [(10i64,'今'),(20i64,'天'),(50i64,'有'),(90i64,'雨')];
        let (times,onset) = align(&x,&y,0,100,Some(55));
        proof {
            let text = seq!['今','天','下','雨'];
            let words = seq![(10i64,'今'),(20i64,'天'),(50i64,'有'),(90i64,'雨')];
            assert(x@ =~= text && y@ =~= words);
            assert(score(text,words,4,4) == 0 && score(text,words,4,2) == 0 && score(text,words,2,4) == 0);
            assert(score(text,words,3,3) == 1);
            assert(score(text,words,3,2) == 1 && score(text,words,2,3) == 1);
            let expected = seq![Some(0i64),Some(20i64),None,Some(90i64),Some(100i64)];
            assert forall |k:int| 0 < k < 4 implies #[trigger] seek(text,words,0,0,0,k) == expected[k] by {
                if k == 3 {
                    assert(seek(text,words,3,3,20,k) == Some(90i64));
                    assert(seek(text,words,3,2,20,k) == Some(90i64));
                }
                if k >= 2 { assert(seek(text,words,2,2,20,k) == expected[k]); }
                assert(seek(text,words,1,1,10,k) == expected[k]);
            }
            let a = anchors(x@,y@,0,100);
            assert(a =~= expected);
            assert(filled(a,0,times@[0]) && filled(a,1,times@[1]) && filled(a,2,times@[2])
                && filled(a,3,times@[3]) && filled(a,4,times@[4]));
            pin_gap(a,1,2,3,times@[2],20,90);
            assert(onset.is_none() && times@ =~= seq![0i64,20i64,55i64,90i64,100i64]);
        }
    }

    fn silent_maximum() {
        let silent = ['甲','乙','丙'];
        let empty:[(i64,char);0] = [];
        let (extreme,_) = align(&silent,&empty,0,i64::MAX,None);
        proof {
            let a = anchors(silent@,empty@,0,i64::MAX);
            assert(filled(a,0,extreme@[0]) && filled(a,1,extreme@[1]) &&
                filled(a,2,extreme@[2]) && filled(a,3,extreme@[3]));
            pin_gap(a,0,1,3,extreme@[1],0,i64::MAX);
            pin_gap(a,0,2,3,extreme@[2],0,i64::MAX);
            assert((2int*i64::MAX)/3 == 2*(i64::MAX/3)) by(compute);
            assert(extreme@[0] == 0 && extreme@[3] == i64::MAX);
            assert(extreme@[1] == i64::MAX/3);
            assert(extreme@[2] == 2*(i64::MAX/3));
        }
    }

    fn camera_tiers(a:i64, b:i64, video:bool) {
        proof {
            assert(frame_pad(100,20,1) == 2 && frame_pad(150,20,1) == 3 &&
                frame_pad(200,20,1) == 4 && frame_pad(250,20,1) == 5 &&
                frame_pad(300,20,1) == 6) by(compute);
            let goal = camera_goal(video,a as int,b as int,20,1);
            let gap = if a >= b { a-b } else { b-a };
            assert(goal == (if !video || gap == 0 { 0int } else if gap < 250000000 { 2int }
                else if gap < 5000000000 { 3int } else if gap < 15000000000 { 4int }
                else if gap < 60000000000 { 5int } else { 6int }));
        }
        let left = Part { start_ns:0, end_ns:a, frames:40 };
        let right = Part { start_ns:b, end_ns:0, frames:40 };
        let join = camera_join(0,&left,&right,Rate(20,1),video).unwrap();
        assert(join.cut == 40);
        if !video || a == b {
            assert(join.blend.is_none());
        } else {
            let (pad,begin,span) = join.blend.unwrap();
            assert(begin+pad == 40 && span == 2*pad);
            proof {
                let gap = if a >= b { a-b } else { b-a };
                assert(span == (if gap < 250000000 { 4int } else if gap < 5000000000 { 6int }
                    else if gap < 15000000000 { 8int } else if gap < 60000000000 { 10int }
                    else { 12int }));
            }
        }
    }

    fn append_mark(a:&[Mark], m:Mark, line:(i64,i64), cut:(i64,i64), last:i64)
        requires ordered_marks(a@), last >= 0,
            forall |k:int| 0 <= k < a.len() ==> (#[trigger] a[k]).end <= last
    {
        let ok = mark_window(line.0,line.1,cut.0,cut.1,last,m.start,m.end);
        if ok {
            assert(ordered_marks(a@.push(m)));
            assert forall |k:int| 0 <= k <= a.len() implies
                (#[trigger] a@.push(m)[k]).end <= m.end by {}
        }
    }

    fn split_mark(base:usize, split:usize, end:usize, lo:usize, hi:usize)
        requires base <= lo < split < hi <= end
    {
        let first = mark_in_row(base,split-base,lo,hi).unwrap();
        let next = mark_in_row(split,end-split,lo,hi).unwrap();
        assert(first.0+base == lo && first.1+base == split);
        assert(next.0 == 0 && next.1+split == hi);
        assert(first.1-first.0+next.1 == hi-lo);
        let after = mark_in_row(hi,6,lo,hi);
        let overflow = mark_in_row(usize::MAX,1,lo,hi);
        assert(after.is_none() && overflow.is_none());
    }

    fn mark_timing() {
        let a = [Mark { start:1500000000, end:3000000000, range:(9,15) }];
        let b = [Mark { start:4000000000, end:4700000000, range:(0,6) }];
        let before = visible(&a,1499999999,1000);
        let half = visible(&a,1580000000,1000);
        let limited = visible(&a,2300000000,700);
        let end = visible(&a,3000000000,1000);
        let explicit = visible(&b,4700000000,1000);
        assert(ordered_marks(a@));
        assert(band(1580000000,1500000000,3000000000) == 500 &&
            band(2300000000,1500000000,3000000000) == 1000) by(compute);
        assert(level(a@[0],1580000000,1000) == 500 && level(a@[0],2300000000,700) == 700);
        assert(before.is_none() && end.is_none() && explicit.is_none());
        assert(half == Some(Visible { range:(9usize,15usize), alpha:500u32 }));
        assert(limited == Some(Visible { range:(9usize,15usize), alpha:700u32 }));
    }

    fn missing_calibration(wide:bool, registered:bool, same_default:bool, standard_rect:bool) {
        let pin = PortraitCheck { wide, video:true, registered, same_default, same_selection:true,
            standard_rect, same_render:false };
        let allowed = matched_render(Some(pin),false,true,true,true);
        assert(!allowed);
    }

    // The surrounding Rust tests also exercise the meter parser, audio
    // buffers, actual frame concatenation, alignment and story files.
    fn mixed_checks() {
        assert(frame_total(500000000,5,1) == Some(2usize)) by(compute);
        assert(frame_total(700000000,5,1) == Some(4usize)) by(compute);
        let lower = frame_count(500000000,Rate(5,1));
        let upper = frame_count(700000000,Rate(5,1));
        assert(lower == Some(2usize) && upper == Some(4usize));
        let peak_limited = trim_db(-211,-28,true);
        let noise = trim_db(-211,-28,false);
        let quiet = trim_db(-700,-990,true);
        let capped = trim_db(-300,-90,true);
        let loud = trim_db(-80,2,true);
        assert(peak_limited == 13 && noise == 0 && quiet == 0 && capped == 40 && loud == -60);
        let overflow = round_frames(usize::MAX,2,3);
        let a = gap_slots(usize::MAX,0,1);
        let b = gap_slots(0,3,3);
        let c = gap_slots(0,1,2);
        let near = gap_time(9,10,usize::MAX-1,usize::MAX);
        let empty = gap_time(9,10,1,0);
        assert(overflow.is_none() && a.is_none() && b.is_none() && c.is_none());
        assert(near == 9 && empty == 9);
        let short = speech_cut(288000,&[0u64;150]);
        let long = speech_cut(288000,&[0u64;152]);
        assert(short.is_none() && long.is_none());
        let pin = PortraitCheck { wide:false, video:true, registered:true, same_default:true,
            same_selection:true, standard_rect:true, same_render:true };
        let ok = matched_render(Some(pin),false,true,true,true);
        let changed = matched_render(Some(pin),false,true,true,false);
        let trial = matched_render(Some(pin),true,true,true,true);
        let missing = matched_render(Some(pin),false,false,true,true);
        let pending = matched_render(Some(pin),false,true,false,true);
        let unchecked = matched_render(None,false,true,true,true);
        let wide = matched_render(Some(PortraitCheck { wide:true, ..pin }),false,true,true,true);
        assert(ok && !changed && !trial && !missing && !pending && !unchecked && !wide);
    }

}
