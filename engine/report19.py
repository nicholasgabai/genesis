"""Aggregate only receipts already reconciled under the operator lock."""
from collections import Counter
from search19 import ARMS,MODELS
from science19 import CASES,alg

def report(items):
    cases=[item['cases'] for item in items]
    work=sum(it['work'] for it in items)
    pairs=items[0]['identities']
    print('campaign families occurrences transfers transitions work verified_cells cells/M')
    cells=set()
    for seed in cases:
        for case,body in seed.items():
            if body[-1]=='finite-fit' and body[4]==[body[2]]:
                cells.add((case,body[2]))
    n=sum(6 for item in items if item['history'])
    print(len(items),n,n-len(items) if n else 0,n*4,work,len(cells),round(len(cells)*10**6/work,5))
    print('identity pairs distinct_maps',len(pairs),len({str(sorted(alg.poly[i].items())) for i,j in pairs}))
    print('case resolved correct_support correct_coefficients false_positive false_rejection contradicted ambiguous unresolved provisional_wrong min_max_ties')
    for name in CASES:
        rows=[data[name] for data in cases]
        x=Counter(row[-1] for row in rows)
        full=[row for row in rows if len(row)>2]
        unique=[row for row in full if row[-1]=='finite-fit']
        correct=sum(t==s[0] for _,_,t,_,s,_ in unique)
        support=sum(t!=None and MODELS[t][2]==MODELS[s[0]][2] for _,_,t,_,s,_ in unique)
        ties=[len(row[1]['full'][1]) for row in full]
        print(name,len(unique),support,correct,len(unique)-correct,
              sum(t!=None and t not in s for _,_,t,_,s,_ in full),
              x['contradicted'],x['ambiguous'],x['unresolved'],
              sum(len(a)==1 and t!=a[0] for _,_,t,a,_,_ in full),min(ties,default=0),max(ties,default=0))
    print('arm candidates training_terms min_max_per_family top8_includes_truth elapsed_ms')
    for arm in ARMS:
        counts=[];attempts=hits=0
        for data in cases:
            terms=0
            for row in data.values():
                if len(row)<3:continue
                best,ties,cuts,early=row[1][arm]
                attempts+=len(cuts)
                terms+=sum(ord(c)-64 for c in cuts)
                hits+=row[2] in early
            counts.append(terms)
        print(arm,attempts,sum(counts),min(counts),max(counts),hits,
              round(sum(item['receipt'][1][arm] for item in items)/1e6,3))
    print('exact replay lookup and validation us by arm',*[round(sum(item['receipt'][1][arm+'_repeat'] for item in items)/1e3,2) for arm in ('memo','inherited')])
    print('seed truth IDs shift_pass_mask graph_packets M1hits fixed_ok adaptive_ok calls work ms validation_ms wave_ms wave_verify_ms prod_overlap_ms check_overlap_ms peak_KiB temp_mC')
    for item in items:
        elapsed,times,calls,rss,conditions=item['receipt']
        row=item['cases']['observed']
        base=[item['seed'],*MODELS[row[2]],row[4],''.join(str(int(x[-1])) for x in item['shift']),len(item['graph'])]
        if not item['cost']:continue
        m,=item['cost']
        print(*base,item['history'][2],*(k[-1] for k in item['history'][1][1]),calls,item['work'],
              *(round(v/1e6,3) for v in (elapsed,times['validation'],m[2],m[3],m[6],m[7])),
              max(rss,m[9]),conditions[0])
